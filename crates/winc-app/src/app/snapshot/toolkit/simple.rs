//! 通用纯文本工具页（GZip / HTML）的交互测试。

use super::*;

fn open_generic(app: &mut App, id: &'static str) -> ToolId {
    let tool = ToolId::Generic(id);
    open_tool(app, tool);
    assert_eq!(app.toolkit.active, Some(tool));
    tool
}

/// 把含 `doc` 的窗格切到前台，便于在快照测试里继续向该文档输入。
fn focus_tool_doc(app: &mut App, doc: winc_editor::DocumentId) {
    if app
        .editor
        .pane_tabs(app.editor.panes.focused)
        .0
        .contains(&doc)
    {
        return;
    }
    if let Some(pane) = app
        .editor
        .panes
        .others
        .iter()
        .find(|pane| pane.tabs.contains(&doc))
    {
        let id = pane.id;
        app.focus_pane(id);
    }
}

#[test]
fn gzip_tool_encodes_and_decodes_through_generic_page() {
    let mut app = toolkit_app();
    open_generic(&mut app, "gzip_codec");
    assert!(has_hit(&app, ToolkitHit::SimpleOption(0, 0)));
    assert!(has_hit(&app, ToolkitHit::SimpleOption(0, 1)));
    app.run(winc_editor::Command::Insert("hello 世界".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let encoded = text(&app, output);
    assert!(!encoded.is_empty());
    assert_eq!(
        winc_toolkit::codec_tools::gzip_decode_text(&encoded).expect("解码"),
        "hello 世界"
    );

    // 切到解压：把编码结果写回输入后运行，得到原文。
    app.set_focus(Focus::Editor);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert(encoded));
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "hello 世界");
}

#[test]
fn html_tool_encodes_and_decodes_through_generic_page() {
    let mut app = toolkit_app();
    open_generic(&mut app, "html_codec");
    app.run(winc_editor::Command::Insert("<b>x & y</b>".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert_eq!(text(&app, output), "&lt;b&gt;x &amp; y&lt;/b&gt;");
    let meta = app.toolkit.simple_meta.clone().expect("输出元信息");
    assert!(meta.contains('→') && meta.contains("字节"), "meta: {meta}");

    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    app.set_focus(Focus::Editor);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert(
        "&lt;b&gt;x &amp; y&lt;/b&gt;".into(),
    ));
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "<b>x & y</b>");
}

#[test]
fn generic_tool_clear_and_copy_shortcuts_work() {
    use winit::keyboard::{Key, NamedKey};

    let mut app = toolkit_app();
    open_generic(&mut app, "html_codec");
    app.run(winc_editor::Command::Insert("<x>".into()));
    paint(&mut app);
    assert!(app.toolkit_shortcut_key(&Key::Named(NamedKey::Enter), "", true, false));
    paint(&mut app);
    assert!(app.toolkit_shortcut_key(&Key::Character("c".into()), "c", true, true));
    assert_eq!(app.clipboard_text().as_deref(), Some("&lt;x&gt;"));
    assert!(app.toolkit_shortcut_key(&Key::Character("l".into()), "l", true, false));
    paint(&mut app);
    let input = app.toolkit.generic.input.expect("输入文档");
    assert_eq!(text(&app, input), "");
}

#[test]
fn jwt_basic_auth_hash_and_hmac_tools_run_through_generic_page() {
    let mut app = toolkit_app();
    open_generic(&mut app, "basic_auth_generator");
    app.toolkit.simple.fields[0].set_text("user");
    app.toolkit.simple.fields[1].set_text("pass");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleField(0)));
    assert!(has_hit(&app, ToolkitHit::SimpleField(1)));
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert_eq!(text(&app, output), "Basic dXNlcjpwYXNz");

    let mut app = toolkit_app();
    open_generic(&mut app, "hash_calculator");
    app.run(winc_editor::Command::Insert("abc".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert_eq!(
        text(&app, output),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    let mut app = toolkit_app();
    open_generic(&mut app, "hmac_generator");
    app.toolkit.simple.fields[0].set_text("key");
    app.run(winc_editor::Command::Insert(
        "The quick brown fox jumps over the lazy dog".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert_eq!(
        text(&app, output),
        "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
    );

    let mut app = toolkit_app();
    open_generic(&mut app, "jwt_parser");
    app.toolkit.simple.fields[0].set_text("secret");
    app.run(winc_editor::Command::Insert("{\"sub\":\"1\"}".into()));
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let token = text(&app, output);
    assert_eq!(token.split('.').count(), 3);
    assert!(token.starts_with("eyJ"));
}

#[test]
fn certificate_public_key_aes_and_otp_tools_run_through_generic_page() {
    let cert = include_str!("../../../../../winc-toolkit/tests/fixtures/test_cert.pem");
    let public = include_str!("../../../../../winc-toolkit/tests/fixtures/test_pub.pem");

    let mut app = toolkit_app();
    open_generic(&mut app, "certificate_decoder");
    app.run(winc_editor::Command::Insert(cert.into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let text_out = text(&app, output);
    assert!(text_out.contains("Subject:"));
    assert!(text_out.contains("SHA-256 Fingerprint:"));

    let mut app = toolkit_app();
    open_generic(&mut app, "public_key_decoder");
    app.run(winc_editor::Command::Insert(public.into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let text_out = text(&app, output);
    assert!(text_out.contains("Type: PUBLIC KEY"));
    assert!(text_out.contains("Algorithm:"));

    let mut app = toolkit_app();
    open_generic(&mut app, "aes_crypto");
    app.toolkit.simple.fields[0].set_text("pw");
    app.run(winc_editor::Command::Insert("secret 文本".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let encrypted = text(&app, output);
    assert!(!encrypted.starts_with("v1:") && !encrypted.is_empty());
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    app.set_focus(Focus::Editor);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert(encrypted));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "secret 文本");

    let mut app = toolkit_app();
    open_generic(&mut app, "otp_generator");
    app.toolkit.simple.fields[0].set_text("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    app.toolkit.simple.fields[1].set_text("1");
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert_eq!(text(&app, output), "287082");
}

#[test]
fn formatter_and_regex_tools_run_through_generic_page() {
    let mut app = toolkit_app();
    open_generic(&mut app, "json_minifier");
    app.run(winc_editor::Command::Insert("b\na\nb".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(14));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert_eq!(text(&app, output), "b\na");
    press(&mut app, ToolkitHit::SimpleToggle(3));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(43));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(15));
    paint(&mut app);
    assert_eq!(text(&app, output), "a\nb");

    let mut app = toolkit_app();
    open_generic(&mut app, "sql_formatter");
    app.run(winc_editor::Command::Insert(
        "select * from users where id=1".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("SELECT"));

    let mut app = toolkit_app();
    open_generic(&mut app, "regex_tester");
    app.toolkit.simple.fields[0].set_text(r"\d+");
    app.toolkit.simple.fields[1].set_text("#");
    app.run(winc_editor::Command::Insert("a1 b22".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("1..2: 1"));
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "a# b#");
}

#[test]
fn markdown_list_media_and_pdf_tools_run_through_generic_page() {
    let mut app = toolkit_app();
    open_generic(&mut app, "markdown_editor");
    app.run(winc_editor::Command::Insert("# Hi\n\n**bold**".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let html = text(&app, output);
    assert!(html.contains(">Hi</h1>"), "{html}");
    assert!(html.contains("<strong>bold</strong>"));

    let mut app = toolkit_app();
    open_generic(&mut app, "list_comparer");
    let list_a = app.toolkit.generic.input.expect("列表 A 文档");
    let list_b = app.toolkit.generic.aux.expect("列表 B 文档");
    let output = app.toolkit.generic.output.expect("结果文档");
    paint(&mut app);
    assert_eq!(app.panes.rects.len(), 3, "列表比较应为三栏工作区");
    app.run(winc_editor::Command::Insert("a\nb".into()));
    paint(&mut app);
    focus_tool_doc(&mut app, list_b);
    paint(&mut app);
    assert_eq!(
        app.editor.active().map(|doc| doc.id),
        Some(list_b),
        "应切到列表 B 窗格"
    );
    app.run(winc_editor::Command::Insert("b\nc".into()));
    paint(&mut app);
    let now = std::time::Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + std::time::Duration::from_millis(450));
    paint(&mut app);
    assert_eq!(text(&app, list_a), "a\nb");
    assert_eq!(text(&app, list_b), "b\nc");
    assert_eq!(text(&app, output), "b");
    press(&mut app, ToolkitHit::SimpleOption(0, 2));
    paint(&mut app);
    assert_eq!(text(&app, output), "a");
    press(&mut app, ToolkitHit::SimpleOption(0, 3));
    paint(&mut app);
    assert_eq!(text(&app, output), "c");
    press(&mut app, ToolkitHit::SimpleOption(0, 0));
    press(&mut app, ToolkitHit::SimpleToggle(2));
    paint(&mut app);
    assert_eq!(text(&app, output), "b\t1");
    assert!(
        !has_hit(&app, ToolkitHit::Run),
        "列表比较自动执行，不再显示独立执行按钮"
    );
}

#[test]
fn list_comparer_three_panes_close_and_restore_both_inputs() {
    let mut app = toolkit_app();
    let tool = open_generic(&mut app, "list_comparer");
    paint(&mut app);
    let list_a = app.toolkit.generic.input.expect("列表 A 文档");
    let list_b = app.toolkit.generic.aux.expect("列表 B 文档");
    let output = app.toolkit.generic.output.expect("结果文档");
    app.run(winc_editor::Command::Insert("alpha\nbeta".into()));
    paint(&mut app);
    focus_tool_doc(&mut app, list_b);
    paint(&mut app);
    app.run(winc_editor::Command::Insert("alpha\ngamma".into()));
    paint(&mut app);
    let now = std::time::Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + std::time::Duration::from_millis(450));
    paint(&mut app);
    assert_eq!(text(&app, output), "alpha");

    // 关闭工具页：三篇文档全部关闭，避免残留窗格；再次打开恢复 A/B 与结果。
    press(&mut app, ToolkitHit::Editor);
    paint(&mut app);
    assert_eq!(app.toolkit.active, None);
    assert_eq!(app.panes.rects.len(), 0, "关闭后应收起工具页拆分");
    for doc in [list_a, list_b, output] {
        assert!(
            app.editor.index_of(doc).is_none(),
            "工具文档 {doc:?} 应已关闭"
        );
    }
    open_tool(&mut app, tool);
    paint(&mut app);
    assert_eq!(app.panes.rects.len(), 3);
    assert_eq!(
        text(&app, app.toolkit.generic.input.expect("恢复 A")),
        "alpha\nbeta"
    );
    assert_eq!(
        text(&app, app.toolkit.generic.aux.expect("恢复 B")),
        "alpha\ngamma"
    );
    assert_eq!(
        text(&app, app.toolkit.generic.output.expect("恢复结果")),
        "alpha"
    );
}

#[test]
fn generic_tool_config_panel_pick_and_save() {
    let dir = tempfile::tempdir().expect("临时目录");
    std::fs::write(dir.path().join("a.txt"), "hello world\nsecond line\n").expect("写文件");

    let mut app = toolkit_app();
    open_generic(&mut app, "folder_analyzer");
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::SimplePick),
        "文件夹分析器应显示选择文件夹按钮"
    );
    app.toolkit_file_opened(dir.path());
    paint(&mut app);
    assert_eq!(
        app.toolkit.simple.fields[0].text(),
        dir.path().to_string_lossy(),
        "选中的路径应写入字段"
    );
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("Files:"));

    let save = dir.path().join("analysis.txt");
    app.toolkit_file_saved(&save);
    assert!(
        std::fs::read_to_string(&save)
            .expect("读取保存文件")
            .contains("Files:")
    );

    let mut app = toolkit_app();
    open_generic(&mut app, "qrcode_tool");
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::SimpleSave),
        "二维码工具应显示保存结果按钮"
    );
}

#[test]
fn aligned_generator_security_and_converter_options() {
    let mut app = toolkit_app();
    open_generic(&mut app, "password_generator");
    app.toolkit.simple.fields[0].set_text("20");
    app.toolkit.simple.fields[1].set_text("3");
    press(&mut app, ToolkitHit::SimpleToggle(3));
    press(&mut app, ToolkitHit::SimpleToggle(4));
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let passwords = text(&app, output);
    assert_eq!(passwords.lines().count(), 3);
    assert!(passwords.lines().all(|line| line.chars().count() == 20));

    let mut app = toolkit_app();
    open_generic(&mut app, "lorem_ipsum");
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).starts_with("Lorem ipsum"));
    press(&mut app, ToolkitHit::SimpleOption(0, 0));
    press(&mut app, ToolkitHit::SimpleToggle(0));
    app.toolkit.simple.fields[0].set_text("4");
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output).split(' ').count(), 4);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(0)));
    press(&mut app, ToolkitHit::SimpleAction(0));
    paint(&mut app);
    assert_eq!(text(&app, output).split(' ').count(), 4);

    let mut app = toolkit_app();
    open_generic(&mut app, "uuid_generator");
    app.toolkit.simple.fields[0].set_text("2");
    press(&mut app, ToolkitHit::SimpleToggle(0));
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let ids = text(&app, output);
    assert_eq!(ids.lines().count(), 2);
    assert!(
        ids.lines()
            .all(|line| line.len() == 36 && line == line.to_uppercase())
    );

    let mut app = toolkit_app();
    open_generic(&mut app, "ulid_generator");
    app.toolkit.simple.fields[0].set_text("3");
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert_eq!(text(&app, output).lines().count(), 3);

    let mut app = toolkit_app();
    open_generic(&mut app, "nanoid_generator");
    app.toolkit.simple.fields[0].set_text("2");
    app.toolkit.simple.fields[1].set_text("8");
    app.toolkit.simple.fields[2].set_text("abc");
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let nano = text(&app, output);
    assert_eq!(nano.lines().count(), 2);
    assert!(
        nano.lines()
            .all(|line| line.len() == 8 && line.chars().all(|ch| "abc".contains(ch)))
    );

    let mut app = toolkit_app();
    open_generic(&mut app, "html_codec");
    press(&mut app, ToolkitHit::SimpleOption(1, 1));
    app.run(winc_editor::Command::Insert("你好".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).is_ascii());

    let mut app = toolkit_app();
    open_generic(&mut app, "basic_auth_generator");
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    app.run(winc_editor::Command::Insert("Basic dXNlcjpwYXNz".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert_eq!(text(&app, output), "Username: user\nPassword: pass");
    assert!(
        !has_hit(&app, ToolkitHit::SimpleField(0)),
        "解码模式隐藏用户名 / 密码字段"
    );
    match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::Rows { rows }) => {
            assert!(
                rows.iter()
                    .any(|(label, value)| label == "Username" && value == "user")
            );
            assert!(
                rows.iter()
                    .any(|(label, value)| label == "Password" && value == "pass")
            );
        }
        _ => panic!("Basic Auth 解码应生成字段卡片"),
    }

    let mut app = toolkit_app();
    open_generic(&mut app, "hmac_generator");
    app.toolkit.simple.fields[0].set_text("key");
    press(&mut app, ToolkitHit::SimpleOption(1, 1));
    app.run(winc_editor::Command::Insert("abc".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let digest = text(&app, output);
    assert_ne!(
        digest,
        winc_toolkit::security_tools::hmac_text(2, "key", "abc").unwrap()
    );
    assert_eq!(
        winc_toolkit::security_tools::encode_digest(
            1,
            &digest_bytes(&winc_toolkit::security_tools::hmac_text(2, "key", "abc").unwrap())
        ),
        digest
    );

    let mut app = toolkit_app();
    open_generic(&mut app, "number_base_converter");
    app.toolkit.simple.fields[0].set_text("16");
    app.run(winc_editor::Command::Insert("FF".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let result = text(&app, output);
    assert!(result.contains("HEX: FF"));
    assert!(result.contains("DEC: 255"));
    assert!(result.contains("BIN: 1111 1111"));

    let mut app = toolkit_app();
    open_generic(&mut app, "timestamp_converter");
    app.toolkit.simple.fields[0].set_text("UTC");
    app.run(winc_editor::Command::Insert("1700000000".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("Unix (seconds): 1700000000"));
}

fn digest_bytes(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .chunks(2)
        .filter_map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect()
}

#[test]
fn aligned_formatter_converter_and_text_options() {
    // 文本处理：按钮动作 + 查找替换
    let mut app = toolkit_app();
    open_generic(&mut app, "json_minifier");
    app.run(winc_editor::Command::Insert("a1 b22".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleToggle(3));
    paint(&mut app);
    app.toolkit.simple.fields[0].set_text(r"(\d+)");
    app.toolkit.simple.fields[1].set_text("[$1]");
    press(&mut app, ToolkitHit::SimpleAction(33));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert_eq!(text(&app, output), "a[1] b[22]");

    // SQL：方言、关键字小写、单行压缩
    let mut app = toolkit_app();
    open_generic(&mut app, "sql_formatter");
    app.toolkit.simple.fields[0].set_text("postgresql");
    app.run(winc_editor::Command::Insert("SELECT *\nFROM users".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    press(&mut app, ToolkitHit::SimpleToggle(0));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let sql = text(&app, output);
    assert!(sql.contains("select") && !sql.contains('\n'));

    // XML：属性换行
    let mut app = toolkit_app();
    open_generic(&mut app, "xml_formatter");
    app.run(winc_editor::Command::Insert(
        r#"<r a="1" b="2"><x>1</x></r>"#.into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleToggle(0));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("a=\"1\"\n  b=\"2\""));

    // YAML：键排序
    let mut app = toolkit_app();
    open_generic(&mut app, "yaml_formatter");
    app.run(winc_editor::Command::Insert("b: 1\na: 2".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleToggle(0));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let yaml = text(&app, output);
    assert!(yaml.find("a:").unwrap() < yaml.find("b:").unwrap());

    // TOML：键重排
    let mut app = toolkit_app();
    open_generic(&mut app, "toml_formatter");
    app.run(winc_editor::Command::Insert("b = 1\na = 2".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleToggle(1));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let toml = text(&app, output);
    assert!(toml.find('a').unwrap() < toml.find('b').unwrap());

    // 正则：标志位与替换模板
    let mut app = toolkit_app();
    open_generic(&mut app, "regex_tester");
    app.toolkit.simple.fields[0].set_text("ABC");
    app.run(winc_editor::Command::Insert("abc ABC".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleToggle(0));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("Matches: 2"));

    // JSON→CSV：分隔符与深层展平
    let mut app = toolkit_app();
    open_generic(&mut app, "json_csv_converter");
    app.toolkit.simple.fields[0].set_text(";");
    press(&mut app, ToolkitHit::SimpleToggle(2));
    app.run(winc_editor::Command::Insert(
        r#"[{"a":{"b":1},"c":"x;y"}]"#.into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let csv_out = text(&app, output);
    assert!(csv_out.contains("a.b;c"), "output: {csv_out:?}");
    assert!(csv_out.contains("\"x;y\""));

    // JSON 数组表格：TSV
    let mut app = toolkit_app();
    open_generic(&mut app, "json_array_table");
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    app.run(winc_editor::Command::Insert(r#"[{"a":1,"b":2}]"#.into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("a\tb"));

    // 颜色转换：RGBA 与命名色
    let mut app = toolkit_app();
    open_generic(&mut app, "color_converter");
    app.run(winc_editor::Command::Insert("rgba(255, 0, 0, 0.5)".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let color = text(&app, output);
    assert!(color.contains("HEX: #ff000080"));
    assert!(color.contains("Alpha: 0.5"));
    assert!(color.contains("Nearest name: red"));

    // IPv4 子网拆分 / IPv6 解析
    let mut app = toolkit_app();
    open_generic(&mut app, "ipv4_subnet_calculator");
    app.toolkit.simple.fields[0].set_text("28");
    app.run(winc_editor::Command::Insert("192.168.1.130/26".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("Split /28: 4 subnet(s)"));

    let mut app = toolkit_app();
    open_generic(&mut app, "ip_parser");
    app.run(winc_editor::Command::Insert("2001:db8::/48".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("CIDR: 2001:db8::/48"));
    assert!(
        has_hit(&app, ToolkitHit::SimpleAction(0)),
        "IP 解析器应提供手动归属地查询按钮"
    );

    // Cron：含秒模式与数量
    let mut app = toolkit_app();
    open_generic(&mut app, "cron_parser");
    app.toolkit.simple.fields[0].set_text("2");
    app.toolkit.simple.fields[1].set_text("UTC");
    press(&mut app, ToolkitHit::SimpleToggle(0));
    app.run(winc_editor::Command::Insert("*/10 * * * * *".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let cron = text(&app, output);
    assert!(cron.contains("Timezone: UTC"));
    assert!(cron.contains("Next:"));
    assert!(cron.contains("Previous:"));
}

#[test]
fn qrcode_tool_scans_image_through_pick() {
    let dir = tempfile::tempdir().expect("临时目录");
    let path = dir.path().join("qr.png");
    let png = winc_toolkit::utility_tools::qrcode_png("scan me", 256).expect("png");
    std::fs::write(&path, png).expect("write png");
    let mut app = toolkit_app();
    open_generic(&mut app, "qrcode_tool");
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    app.toolkit_file_opened(&path);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert_eq!(text(&app, output), "scan me");
}

#[test]
fn generic_tools_isolate_and_restore_their_state() {
    let mut app = toolkit_app();
    open_generic(&mut app, "html_codec");
    app.run(winc_editor::Command::Insert("<b>x</b>".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let html_output = app.toolkit.generic.output.expect("HTML 输出文档");
    assert_eq!(text(&app, html_output), "<b>x</b>");
    assert_eq!(app.toolkit.simple.choices[0], 1);

    // 切到另一个通用工具：不能带入 HTML 的输入、输出或选项。
    open_generic(&mut app, "gzip_codec");
    assert_eq!(app.toolkit.simple.tool, Some("gzip_codec"));
    let gzip_input = app.toolkit.generic.input.expect("GZip 输入文档");
    let gzip_output = app.toolkit.generic.output.expect("GZip 输出文档");
    assert_eq!(text(&app, gzip_input), "");
    assert_eq!(text(&app, gzip_output), "");
    assert_eq!(app.toolkit.simple.choices[0], 0);

    app.run(winc_editor::Command::Insert("hello".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let encoded = text(&app, gzip_output);
    assert!(!encoded.is_empty());

    // 切回 HTML：输入、输出、方向选项都恢复；切到编辑器再打开同样恢复。
    open_generic(&mut app, "html_codec");
    let html_input = app.toolkit.generic.input.expect("HTML 输入文档");
    let html_output = app.toolkit.generic.output.expect("HTML 输出文档");
    assert_eq!(text(&app, html_input), "<b>x</b>");
    assert_eq!(text(&app, html_output), "<b>x</b>");
    assert_eq!(app.toolkit.simple.choices[0], 1);

    press(&mut app, ToolkitHit::Editor);
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);
    open_generic(&mut app, "html_codec");
    let html_input = app.toolkit.generic.input.expect("HTML 输入文档");
    let html_output = app.toolkit.generic.output.expect("HTML 输出文档");
    assert_eq!(text(&app, html_input), "<b>x</b>");
    assert_eq!(text(&app, html_output), "<b>x</b>");
    assert_eq!(app.toolkit.simple.choices[0], 1);
}

#[test]
fn qrcode_defaults_to_scan_auto_generates_and_saves_png() {
    let dir = tempfile::tempdir().expect("临时目录");
    let mut app = toolkit_app();
    open_generic(&mut app, "qrcode_tool");
    assert_eq!(app.toolkit.simple.choices[0], 1, "二维码默认进入扫描模式");
    press(&mut app, ToolkitHit::SimpleOption(0, 0));
    paint(&mut app);
    app.run(winc_editor::Command::Insert("hello qr".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    let output = app.toolkit.generic.output.expect("二维码输出");
    assert!(text(&app, output).contains("<svg"));

    let png = dir.path().join("qr.png");
    app.toolkit_file_saved(&png);
    let bytes = std::fs::read(&png).expect("读取二维码 PNG");
    assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));

    let svg = dir.path().join("qr.svg");
    app.toolkit_file_saved(&svg);
    let svg_text = std::fs::read_to_string(&svg).expect("读取二维码 SVG");
    assert!(svg_text.contains("<svg"));
}

#[test]
fn security_fields_are_masked_and_aes_otp_auto_run() {
    let mut app = toolkit_app();
    open_generic(&mut app, "aes_crypto");
    assert!(app.toolkit.simple.fields[0].is_masked());
    app.toolkit.simple.fields[0].set_text("pw");
    app.run(winc_editor::Command::Insert("secret".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    let output = app.toolkit.generic.output.expect("AES 输出");
    assert!(!text(&app, output).is_empty());

    let mut app = toolkit_app();
    open_generic(&mut app, "basic_auth_generator");
    assert!(app.toolkit.simple.fields[1].is_masked());
    let mut app = toolkit_app();
    open_generic(&mut app, "hmac_generator");
    assert!(app.toolkit.simple.fields[0].is_masked());

    let mut app = toolkit_app();
    open_generic(&mut app, "otp_generator");
    app.toolkit.simple.fields[0].set_text("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    app.simple_field_edited();
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("OTP 输出");
    let totp = text(&app, output);
    assert_eq!(totp.lines().next().map(str::len), Some(6), "{totp}");
    assert!(!totp.contains("Remaining:"), "倒计时文案应本地化");
    assert!(totp.lines().count() >= 2, "{totp}");
    let now = Instant::now();
    app.toolkit_tick(now + Duration::from_secs(1));
    let updated = text(&app, output);
    assert!(!updated.contains("Remaining:"));
    assert!(updated.lines().count() >= 2);

    // HOTP 空计数器按 0 计算（对齐 qraft 数字输入框语义）。
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    app.toolkit.simple.fields[0].set_text("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    app.toolkit.simple.fields[1].set_text("");
    app.toolkit.simple.fields[1].set_text("x");
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(text(&app, output).contains("non-negative integer"));
    app.toolkit.simple.fields[1].set_text("");
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let blank = text(&app, output);
    assert_eq!(blank.lines().next(), Some("755224"), "{blank}");
}

#[test]
fn gzip_text_mode_reports_compression_ratio() {
    let mut app = toolkit_app();
    open_generic(&mut app, "gzip_codec");
    let text_input = "hello gzip ratio ".repeat(40);
    app.run(winc_editor::Command::Insert(text_input));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    paint(&mut app);
    let meta = app.toolkit.simple_meta.as_deref().expect("压缩率元信息");
    assert!(meta.contains('%'), "{meta}");
    assert!(meta.contains('→'), "{meta}");
    assert!(
        !meta.contains("bytes"),
        "文本压缩率不显示原始字节 meta：{meta}"
    );
}

#[test]
fn duplicate_detector_validates_and_writes_dedupe_back() {
    let mut app = toolkit_app();
    open_generic(&mut app, "duplicate_detector");
    let input_doc = app.toolkit.generic.input.expect("输入文档");
    app.run(winc_editor::Command::Insert("a\nb\na".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    app.toolkit.simple.fields[0].set_text("bad");
    app.toolkit.simple.fields[1].set_text("1");
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("substring offset"));
    assert_eq!(text(&app, input_doc), "a\nb\na", "校验失败不改写输入");

    app.toolkit.simple.fields[0].set_text("0");
    app.toolkit.simple.fields[1].set_text("1");
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    assert_eq!(text(&app, input_doc), "a\nb", "去重应写回输入文档");
    assert!(text(&app, output).contains("a\t1"));
}

#[test]
fn sql_formatter_rejects_unknown_dialect_and_indent() {
    let mut app = toolkit_app();
    open_generic(&mut app, "sql_formatter");
    app.toolkit.simple.fields[0].set_text("unknown");
    app.run(winc_editor::Command::Insert("select 1".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("unsupported SQL dialect"));
    app.toolkit.simple.fields[0].set_text("sql");
    app.toolkit.simple.fields[1].set_text("weird");
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(text(&app, output).contains("unsupported indent"));
}

#[test]
fn hash_file_rehashes_when_algorithm_changes() {
    let dir = tempfile::tempdir().expect("临时目录");
    let file = dir.path().join("data.txt");
    std::fs::write(&file, "abc").expect("写文件");
    let mut app = toolkit_app();
    open_generic(&mut app, "hash_calculator");
    press(&mut app, ToolkitHit::SimpleOption(1, 1));
    app.toolkit.simple.fields[0].set_text(&file.to_string_lossy());
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).starts_with("ba7816bf"));
    press(&mut app, ToolkitHit::SimpleOption(0, 0));
    paint(&mut app);
    assert_eq!(text(&app, output), "900150983cd24fb0d6963f7d28e17f72");
}

#[test]
fn markdown_editor_opens_content_in_editor_preview() {
    let mut app = toolkit_app();
    open_generic(&mut app, "markdown_editor");
    app.run(winc_editor::Command::Insert("# Hi".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(0));
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);
    let doc = app.editor.active().expect("编辑器文档");
    assert_eq!(doc.highlighter.language().id, "markdown");
    assert_eq!(doc.preview_mode(), winc_editor::PreviewMode::Preview);
}

#[test]
fn markdown_multidoc_open_save_close_and_persist() {
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().expect("临时目录");
    let prefs = dir.path().join("tool_prefs.json");
    let mut app = toolkit_app();
    app.toolkit.prefs_path = Some(prefs.clone());
    open_generic(&mut app, "markdown_editor");
    assert_eq!(app.toolkit.markdown_docs.len(), 1);
    assert_eq!(app.toolkit.markdown_docs[0].title, "md-1");
    for action in 3..=7 {
        assert!(has_hit(&app, ToolkitHit::SimpleAction(action)));
    }
    assert!(has_hit(&app, ToolkitHit::MarkdownTab(0)));
    assert!(has_hit(&app, ToolkitHit::MarkdownTabNew));

    // 输入标题后自动命名跟随，并生成 HTML。
    let input = app.toolkit.generic.input.expect("Markdown 输入");
    app.run(winc_editor::Command::Insert(
        "# Hello Markdown\nbody".into(),
    ));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    paint(&mut app);
    assert_eq!(app.toolkit.markdown_docs[0].title, "Hello Markdown");
    assert!(app.toolkit.markdown_docs[0].is_dirty());
    let output = app.toolkit.generic.output.expect("Markdown 输出");
    assert!(text(&app, output).contains(">Hello Markdown</h1>"));

    // 「+」新建第二个文档并切换。
    press(&mut app, ToolkitHit::MarkdownTabNew);
    paint(&mut app);
    assert_eq!(app.toolkit.markdown_docs.len(), 2);
    assert_eq!(app.markdown_active_index(), Some(1));
    assert_eq!(app.toolkit.markdown_docs[1].title, "md-2");
    assert_eq!(text(&app, input), "");
    press(&mut app, ToolkitHit::MarkdownTab(0));
    paint(&mut app);
    assert_eq!(app.markdown_active_index(), Some(0));
    assert_eq!(text(&app, input), "# Hello Markdown\nbody");

    // 另存为绑定路径并清除脏状态。
    let saved = dir.path().join("note.md");
    press(&mut app, ToolkitHit::SimpleAction(6));
    assert!(app.toolkit.markdown_save_doc);
    app.on_picked(
        crate::app::Pick::ToolkitSave {
            name: "note.md".into(),
        },
        Some(saved.clone()),
    );
    paint(&mut app);
    assert_eq!(
        std::fs::read_to_string(&saved).expect("Markdown 文件"),
        "# Hello Markdown\nbody"
    );
    assert_eq!(app.toolkit.markdown_docs[0].title, "note.md");
    assert_eq!(
        app.toolkit.markdown_docs[0].path.as_deref(),
        Some(saved.to_str().expect("路径"))
    );
    assert!(!app.toolkit.markdown_docs[0].is_dirty());

    // 打开磁盘 .md 文件作为新文档（同路径复用另测）。
    let other = dir.path().join("other.md");
    std::fs::write(&other, "# Other\n").expect("写 other");
    app.on_picked(
        crate::app::Pick::ToolkitOpen {
            extensions: Box::default(),
        },
        Some(other.clone()),
    );
    paint(&mut app);
    assert_eq!(app.toolkit.markdown_docs.len(), 3);
    assert_eq!(app.markdown_active_index(), Some(2));
    assert_eq!(app.toolkit.markdown_docs[2].title, "other.md");
    assert_eq!(text(&app, input), "# Other\n");

    // 修改后直接保存写回路径；关闭时未保存则弹出「保存 / 不保存 / 取消」。
    app.run(winc_editor::Command::Insert("# Other changed\n".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    press(&mut app, ToolkitHit::MarkdownTabClose(2));
    paint(&mut app);
    assert!(app.overlays.alert.is_some(), "脏文档关闭应先确认");
    press_alert_button(&mut app, 0);
    paint(&mut app);
    assert_eq!(
        std::fs::read_to_string(&other).expect("保存后的 other"),
        "# Other\n# Other changed\n"
    );
    assert_eq!(app.toolkit.markdown_docs.len(), 2, "保存并关闭应移除标签");
    assert_eq!(app.markdown_active_index(), Some(1));

    // 偏好写回后重新加载，文档与内容恢复。
    app.toolkit_flush_prefs();
    let mut reloaded = toolkit_app();
    reloaded.toolkit.prefs_path = Some(prefs);
    reloaded.toolkit_load_prefs();
    assert_eq!(reloaded.toolkit.markdown_docs.len(), 2);
    assert_eq!(reloaded.toolkit.markdown_docs[0].title, "note.md");
    assert_eq!(
        reloaded.toolkit.markdown_docs[0].content,
        "# Hello Markdown\nbody"
    );
    assert_eq!(reloaded.toolkit.markdown_docs[1].title, "md-2");
}

#[test]
fn markdown_paste_asset_uses_mdasset_namespace() {
    let dir = tempfile::tempdir().expect("临时目录");
    let mut app = toolkit_app();
    app.toolkit.prefs_path = Some(dir.path().join("tool_prefs.json"));
    let png = winc_toolkit::utility_tools::qrcode_png("asset", 32).expect("png");
    app.clipboard.copied_image = Some(png);
    open_generic(&mut app, "markdown_editor");
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(2));
    paint(&mut app);
    let input = app.toolkit.generic.input.expect("Markdown 输入");
    let content = text(&app, input);
    assert!(content.contains("![image](mdasset:img-"), "{content}");
    let url = content
        .split("mdasset:")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .expect("asset name");
    assert!(url.ends_with(".png"), "{url}");
    assert!(dir.path().join("markdown_assets").join(url).is_file());
    assert!(
        crate::app::preview::markdown::asset_path(Some(dir.path()), &format!("mdasset:{url}"))
            .is_some()
    );
}

#[test]
fn markdown_tab_context_menu_renames_and_pins() {
    let mut app = toolkit_app();
    open_generic(&mut app, "markdown_editor");
    let point = at(&app, ToolkitHit::MarkdownTab(0));
    assert!(app.toolkit_context_click(point.0, point.1));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::MarkdownTabMenuRename(0)));
    assert!(has_hit(&app, ToolkitHit::MarkdownTabMenuPin(0)));
    assert!(has_hit(&app, ToolkitHit::MarkdownTabMenuClose(0)));
    press(&mut app, ToolkitHit::MarkdownTabMenuPin(0));
    paint(&mut app);
    assert!(app.toolkit.markdown_docs[0].pinned);

    let point = at(&app, ToolkitHit::MarkdownTab(0));
    assert!(app.toolkit_context_click(point.0, point.1));
    paint(&mut app);
    press(&mut app, ToolkitHit::MarkdownTabMenuRename(0));
    assert_eq!(app.focus, Focus::ToolkitTabRename);
    if let Some((_, field)) = app.toolkit.markdown_tab_rename.as_mut() {
        field.set_text("Renamed note");
    }
    app.finish_toolkit_tab_rename(true);
    assert_eq!(app.toolkit.markdown_docs[0].title, "Renamed note");
    assert!(app.toolkit.markdown_docs[0].auto_title.is_none());

    // 固定的标签即使内容为空关闭前也会确认。
    paint(&mut app);
    press(&mut app, ToolkitHit::MarkdownTabClose(0));
    paint(&mut app);
    assert!(app.overlays.alert.is_some(), "固定标签关闭应先确认");
    press_alert_button(&mut app, 0);
    paint(&mut app);
    assert!(app.toolkit.markdown_docs.is_empty());
    assert_eq!(app.markdown_active_index(), None);
}

#[test]
fn folder_analyzer_picker_matches_mode() {
    use crate::app::toolkit::simple::{MAX_CHOICES, picks_folder};
    let mut choices = [0_usize; MAX_CHOICES];
    assert!(picks_folder("folder_analyzer", &choices));
    choices[0] = 1;
    assert!(picks_folder("folder_analyzer", &choices));
    choices[0] = 2;
    assert!(
        !picks_folder("folder_analyzer", &choices),
        "文件检查模式应选择单个文件"
    );
    assert!(!picks_folder("image_metadata", &choices));
    assert!(!picks_folder("qrcode_tool", &choices));
}

#[test]
fn image_and_folder_tools_use_new_options() {
    let dir = tempfile::tempdir().expect("临时目录");
    let source = dir.path().join("in.png");
    let png = winc_toolkit::utility_tools::qrcode_png("img", 64).expect("png");
    std::fs::write(&source, png).expect("save png");

    let mut app = toolkit_app();
    open_generic(&mut app, "image_converter");
    app.toolkit.simple.fields[1].set_text("4");
    app.toolkit_file_opened(&source);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let report = text(&app, output);
    assert!(report.contains("Size: 4x4"), "report: {report}");
    assert!(dir.path().join("in-converted.png").exists());

    let mut app = toolkit_app();
    open_generic(&mut app, "png_compressor");
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    press(&mut app, ToolkitHit::SimpleToggle(0));
    app.toolkit_file_opened(&source);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("Mode: lossy"));

    std::fs::write(dir.path().join("note.txt"), "hello search\n").expect("write");
    let mut app = toolkit_app();
    open_generic(&mut app, "folder_analyzer");
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    app.toolkit.simple.fields[1].set_text("hello");
    app.toolkit.simple.fields[2].set_text("txt");
    app.toolkit_file_opened(dir.path());
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let report = text(&app, output);
    assert!(report.contains("note.txt (1 matches):"), "{report}");
    assert!(report.contains("1:0: hello search"), "{report}");
}

#[test]
fn generic_tool_output_can_be_sent_to_other_tools() {
    let mut app = toolkit_app();
    open_generic(&mut app, "html_codec");
    paint(&mut app);
    assert!(
        !has_hit(&app, ToolkitHit::SendMenu),
        "没有输出时不显示「发送到」按钮"
    );
    app.run(winc_editor::Command::Insert("<b>x</b>".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SendMenu));
    press(&mut app, ToolkitHit::SendMenu);
    paint(&mut app);
    assert!(has_hit(
        &app,
        ToolkitHit::SendPick(crate::app::toolkit::SendTarget::CompareA)
    ));
    press(
        &mut app,
        ToolkitHit::SendPick(crate::app::toolkit::SendTarget::CompareA),
    );
    paint(&mut app);
    assert_eq!(app.toolkit_page(), Some(ToolId::TextCompare));
    let compare_input = app.toolkit.compare.input.expect("文本比较输入");
    assert_eq!(text(&app, compare_input), "&lt;b&gt;x&lt;/b&gt;");
}

#[test]
fn generic_tool_output_sends_to_hash_and_text_processor() {
    use crate::app::toolkit::SendTarget;

    let mut app = toolkit_app();
    open_generic(&mut app, "html_codec");
    app.run(winc_editor::Command::Insert("a&b".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    press(&mut app, ToolkitHit::SendMenu);
    paint(&mut app);
    assert!(has_hit(
        &app,
        ToolkitHit::SendPick(SendTarget::HashCalculator)
    ));
    assert!(has_hit(
        &app,
        ToolkitHit::SendPick(SendTarget::TextMinifier)
    ));
    press(&mut app, ToolkitHit::SendPick(SendTarget::HashCalculator));
    paint(&mut app);
    assert_eq!(app.toolkit.active, Some(ToolId::Generic("hash_calculator")));
    assert_eq!(
        app.toolkit.simple.choices[1], 0,
        "发往哈希工具应切回文本模式"
    );
    let hash_input = app.toolkit.generic.input.expect("哈希输入文档");
    assert_eq!(text(&app, hash_input), "a&amp;b");

    // 再从哈希工具发往文本处理：输入被替换。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("abc".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    press(&mut app, ToolkitHit::SendMenu);
    paint(&mut app);
    press(&mut app, ToolkitHit::SendPick(SendTarget::TextMinifier));
    paint(&mut app);
    assert_eq!(app.toolkit.active, Some(ToolId::Generic("json_minifier")));
    let text_input = app.toolkit.generic.input.expect("文本处理输入文档");
    assert_eq!(
        text(&app, text_input),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn cron_presets_and_field_validation_match_qraft() {
    let mut app = toolkit_app();
    open_generic(&mut app, "cron_parser");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(1)));
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    let input = app.toolkit.generic.input.expect("Cron 输入文档");
    assert_eq!(text(&app, input), "*/5 * * * *");
    let output = app.toolkit.generic.output.expect("Cron 输出文档");
    assert!(text(&app, output).contains("Next:"));

    // 未开启秒字段时输入 6 段应报字段数量错误，而不是静默按秒解析。
    app.set_focus(Focus::Editor);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("*/10 * * * * *".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(
        text(&app, output).contains("must have 5 fields"),
        "output: {:?}",
        text(&app, output)
    );

    // 开启秒字段后，5 段表达式直接报字段数量错误；预设仍自动补齐秒位。
    press(&mut app, ToolkitHit::SimpleToggle(0));
    paint(&mut app);
    app.set_focus(Focus::Editor);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("*/5 * * * *".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(
        text(&app, output).contains("must have 6 fields"),
        "output: {:?}",
        text(&app, output)
    );
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    assert_eq!(text(&app, input), "0 */5 * * * *");
    assert!(text(&app, output).contains("Next:"));
}

#[test]
fn timestamp_now_action_fills_current_millis() {
    let mut app = toolkit_app();
    open_generic(&mut app, "timestamp_converter");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(0)));
    assert!(has_hit(&app, ToolkitHit::TimestampCopyNow));
    press(&mut app, ToolkitHit::TimestampCopyNow);
    paint(&mut app);
    let copied: i64 = app
        .clipboard_text()
        .expect("当前时间戳已复制")
        .parse()
        .expect("毫秒时间戳");
    assert!(copied > 1_700_000_000_000, "copied: {copied}");
    press(&mut app, ToolkitHit::SimpleAction(0));
    paint(&mut app);
    let input = app.toolkit.generic.input.expect("时间戳输入文档");
    let millis: i64 = text(&app, input).parse().expect("毫秒时间戳");
    assert!(millis > 1_700_000_000_000, "millis: {millis}");
    let output = app.toolkit.generic.output.expect("时间戳输出文档");
    let out = text(&app, output);
    let seconds = out
        .lines()
        .find_map(|line| line.strip_prefix("Unix (seconds): "))
        .expect("Unix seconds 行");
    let seconds: i64 = seconds.parse().expect("秒时间戳");
    assert!((seconds - millis / 1000).abs() <= 1);

    // 「现在 (秒)」直接填入秒级时间戳并自动转换。
    assert!(has_hit(&app, ToolkitHit::SimpleAction(1)));
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    let secs: i64 = text(&app, input).parse().expect("秒时间戳输入");
    assert!((secs - millis / 1000).abs() <= 2, "secs: {secs}");
}

#[test]
fn clear_shortcut_resets_secret_fields_and_empty_auto_run_clears_output() {
    use winit::keyboard::Key;

    let mut app = toolkit_app();
    open_generic(&mut app, "aes_crypto");
    app.toolkit.simple.fields[0].set_text("pw");
    app.run(winc_editor::Command::Insert("secret".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    let output = app.toolkit.generic.output.expect("AES 输出");
    assert!(!text(&app, output).is_empty());
    assert!(app.toolkit_shortcut_key(&Key::Character("l".into()), "l", true, false));
    paint(&mut app);
    assert!(
        app.toolkit.simple.fields[0].text().is_empty(),
        "清空应清除密钥"
    );
    assert!(text(&app, output).is_empty());

    let mut app = toolkit_app();
    open_generic(&mut app, "otp_generator");
    app.toolkit.simple.fields[0].set_text("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    app.toolkit.simple.fields[2].set_text("123456");
    paint(&mut app);
    assert!(app.toolkit_shortcut_key(&Key::Character("l".into()), "l", true, false));
    paint(&mut app);
    assert!(app.toolkit.simple.fields[0].text().is_empty());
    assert!(app.toolkit.simple.fields[2].text().is_empty());

    // 自动执行工具删除输入后，异步自动执行应清空旧输出，而不是留下过期结果。
    let mut app = toolkit_app();
    open_generic(&mut app, "html_codec");
    app.run(winc_editor::Command::Insert("<x>".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    let output = app.toolkit.generic.output.expect("HTML 输出");
    assert_eq!(text(&app, output), "&lt;x&gt;");
    app.set_focus(Focus::Editor);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    assert!(text(&app, output).is_empty(), "空输入应清空自动执行输出");
}

#[test]
fn generator_and_duplicate_empty_field_fallbacks_match_qraft() {
    let mut app = toolkit_app();
    open_generic(&mut app, "lorem_ipsum");
    app.toolkit.simple.fields[0].set_text("");
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Lorem 输出");
    let lorem = text(&app, output);
    assert!(lorem.starts_with("Lorem ipsum"));
    assert!(!lorem.contains("\n\n"), "空数量应兜底为 1 段: {lorem:?}");

    let mut app = toolkit_app();
    open_generic(&mut app, "ulid_generator");
    app.toolkit.simple.fields[0].set_text("");
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("ULID 输出");
    assert_eq!(text(&app, output).lines().count(), 1);

    let mut app = toolkit_app();
    open_generic(&mut app, "password_generator");
    app.toolkit.simple.fields[0].set_text("");
    app.toolkit.simple.fields[1].set_text("");
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("密码输出");
    let passwords = text(&app, output);
    assert_eq!(passwords.lines().count(), 1);
    assert_eq!(passwords.chars().count(), 4, "空长度应兜底为 4");
    let meta = app.toolkit.simple_meta.clone().expect("密码强度信息");
    assert!(meta.contains('·') && meta.contains("位"), "meta: {meta}");

    let mut app = toolkit_app();
    open_generic(&mut app, "nanoid_generator");
    app.toolkit.simple.fields[0].set_text("50");
    app.toolkit.simple.fields[1].set_text("1");
    app.toolkit.simple.fields[2].set_text(" a");
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("NanoID 输出");
    let ids = text(&app, output);
    assert_eq!(ids.lines().count(), 50);
    assert!(
        ids.lines().any(|line| line == " "),
        "字母表中的空格应原样保留"
    );

    let mut app = toolkit_app();
    open_generic(&mut app, "cron_parser");
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Cron 输出");
    assert!(text(&app, output).is_empty(), "空表达式应保持空输出");

    let mut app = toolkit_app();
    open_generic(&mut app, "duplicate_detector");
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    app.toolkit.simple.fields[0].set_text("");
    app.toolkit.simple.fields[1].set_text("");
    app.run(winc_editor::Command::Insert("a\nb\na".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("重复检测输出");
    assert!(text(&app, output).is_empty(), "空子串应视为长度 0");
    assert!(app.toolkit.message.is_none(), "空子串不应报错");
}

#[test]
fn qrcode_file_open_switches_from_generate_to_scan() {
    let dir = tempfile::tempdir().expect("临时目录");
    let path = dir.path().join("qr.png");
    let png = winc_toolkit::utility_tools::qrcode_png("dropped", 128).expect("png");
    std::fs::write(&path, png).expect("write png");
    let mut app = toolkit_app();
    open_generic(&mut app, "qrcode_tool");
    press(&mut app, ToolkitHit::SimpleOption(0, 0));
    app.run(winc_editor::Command::Insert("generated".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(app.toolkit.simple.choices[0], 0);
    app.toolkit_file_opened(&path);
    paint(&mut app);
    assert_eq!(app.toolkit.simple.choices[0], 1, "拖入图片应切回扫描模式");
    let output = app.toolkit.generic.output.expect("二维码输出");
    assert_eq!(text(&app, output), "dropped");
}

#[test]
fn text_processor_use_output_as_input_clears_output() {
    let mut app = toolkit_app();
    open_generic(&mut app, "json_minifier");
    app.run(winc_editor::Command::Insert("a b".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(15));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("文本处理输出");
    assert_eq!(text(&app, output), "a b");
    press(&mut app, ToolkitHit::SimpleToggle(3));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(43));
    paint(&mut app);
    let input = app.toolkit.generic.input.expect("文本处理输入");
    assert_eq!(text(&app, input), "a b");
    assert!(text(&app, output).is_empty(), "回填输入后应清空输出");
}

#[test]
fn conditional_config_rows_follow_mode_selection() {
    let mut app = toolkit_app();
    open_generic(&mut app, "html_codec");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleOption(1, 0)));
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    assert!(
        !has_hit(&app, ToolkitHit::SimpleOption(1, 0)),
        "解码模式不显示转义级别"
    );

    let mut app = toolkit_app();
    open_generic(&mut app, "json_csv_converter");
    paint(&mut app);
    assert!(!has_hit(&app, ToolkitHit::SimpleToggle(0)));
    assert!(!has_hit(&app, ToolkitHit::SimpleToggle(1)));
    assert!(has_hit(&app, ToolkitHit::SimpleToggle(2)));
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleToggle(0)));
    assert!(has_hit(&app, ToolkitHit::SimpleToggle(1)));
    assert!(!has_hit(&app, ToolkitHit::SimpleToggle(2)));

    let mut app = toolkit_app();
    open_generic(&mut app, "sql_formatter");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SqlSelect(1)));
    press(&mut app, ToolkitHit::SimpleToggle(0));
    paint(&mut app);
    assert!(
        !has_hit(&app, ToolkitHit::SqlSelect(1)),
        "压缩模式隐藏缩进选择"
    );

    let mut app = toolkit_app();
    open_generic(&mut app, "otp_generator");
    paint(&mut app);
    assert!(!has_hit(&app, ToolkitHit::SimpleField(1)));
    assert!(!has_hit(&app, ToolkitHit::SimpleField(2)));
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::SimpleField(1)),
        "HOTP 才显示计数器"
    );
    press(&mut app, ToolkitHit::SimpleToggle(0));
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::SimpleField(2)),
        "校验开关才显示校验码"
    );

    let mut app = toolkit_app();
    open_generic(&mut app, "json_minifier");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(0)));
    assert!(
        !has_hit(&app, ToolkitHit::SimpleAction(16)),
        "进阶动作默认折叠"
    );
    assert!(
        !has_hit(&app, ToolkitHit::SimpleField(0)),
        "进阶字段默认折叠"
    );
    press(&mut app, ToolkitHit::SimpleToggle(3));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(16)));
    assert!(has_hit(&app, ToolkitHit::SimpleField(0)));
    assert!(has_hit(&app, ToolkitHit::SimpleToggle(0)));
}

#[test]
fn duplicate_detector_exports_tsv_with_bom_and_header() {
    let dir = tempfile::tempdir().expect("临时目录");
    let path = dir.path().join("duplicates.tsv");
    let mut app = toolkit_app();
    open_generic(&mut app, "duplicate_detector");
    app.run(winc_editor::Command::Insert("a\nb\na".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    app.toolkit_file_saved(&path);
    let bytes = std::fs::read(&path).expect("读取导出 TSV");
    assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "导出应带 UTF-8 BOM");
    let content = String::from_utf8(bytes).expect("UTF-8");
    assert!(content.contains("Value\tCount\na\t2"), "{content:?}");
}

#[test]
fn gzip_file_mode_compresses_and_decompresses_through_pick() {
    let dir = tempfile::tempdir().expect("临时目录");
    let source = dir.path().join("note.txt");
    std::fs::write(&source, "hello gzip").expect("写源文件");
    let mut app = toolkit_app();
    open_generic(&mut app, "gzip_codec");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimplePick));
    assert!(!has_hit(&app, ToolkitHit::SimpleSave));
    app.toolkit_file_opened(&source);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("GZip 输出");
    let report = text(&app, output);
    assert!(report.contains("File: note.txt.gz"), "{report}");
    assert!(report.contains("Saving:"), "{report}");
    assert!(has_hit(&app, ToolkitHit::SimpleSave));
    let compressed_path = dir.path().join("note.txt.gz");
    app.toolkit_file_saved(&compressed_path);
    let compressed = std::fs::read(&compressed_path).expect("读取 .gz");
    assert!(compressed.starts_with(&[0x1F, 0x8B]));
    assert_eq!(
        winc_toolkit::codec_tools::gzip_decode_bytes_text(&compressed).expect("解压"),
        "hello gzip"
    );

    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    app.toolkit_file_opened(&compressed_path);
    paint(&mut app);
    let report = text(&app, output);
    assert!(report.contains("File: note.txt"), "{report}");
    let restored_path = dir.path().join("restored.txt");
    app.toolkit_file_saved(&restored_path);
    assert_eq!(
        std::fs::read_to_string(&restored_path).expect("读取解压文件"),
        "hello gzip"
    );
}

#[test]
fn regex_tester_supports_explain_debug_codegen_and_unit_tests() {
    let mut app = toolkit_app();
    open_generic(&mut app, "regex_tester");
    app.toolkit.simple.fields[0].set_text("(?P<year>\\d{4})");
    app.run(winc_editor::Command::Insert("in 2024 and 2025".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");

    // 解释视图：模式选项切换后基础模式行隐藏，输出逐 token 解释树。
    press(&mut app, ToolkitHit::SimpleOption(1, 1));
    paint(&mut app);
    assert!(!has_hit(&app, ToolkitHit::SimpleOption(0, 0)));
    assert!(text(&app, output).contains("Named capturing group"));

    // 调试视图：逐位置回放。
    press(&mut app, ToolkitHit::SimpleOption(1, 2));
    paint(&mut app);
    assert!(text(&app, output).contains("Matches: 2"));

    // 代码生成视图：语言行显隐与语言切换。
    press(&mut app, ToolkitHit::SimpleOption(1, 3));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleOption(2, 2)));
    press(&mut app, ToolkitHit::SimpleOption(2, 2));
    paint(&mut app);
    let code = text(&app, output);
    assert!(code.contains("re"), "{code}");

    // 单元测试视图：测试用例字段显隐并输出报告。
    press(&mut app, ToolkitHit::SimpleOption(1, 4));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleField(2)));
    app.toolkit.simple.fields[2].set_text(
        r#"[{"description":"year","text":"2024","shouldMatch":true,"expectedMatch":"2024"}]"#,
    );
    app.toolkit.simple.action = None;
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let report = text(&app, output);
    assert!(report.contains("[PASS] year"), "{report}");

    // 切回结果视图恢复匹配列表。
    press(&mut app, ToolkitHit::SimpleOption(1, 0));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleOption(0, 0)));
    assert!(text(&app, output).contains("in") || text(&app, output).contains("2024"));
}

#[test]
fn regex_session_persists_across_restart() {
    let dir = tempfile::tempdir().expect("临时目录");
    let prefs = dir.path().join("tool_prefs.json");
    let mut app = toolkit_app();
    app.toolkit.prefs_path = Some(prefs.clone());
    open_generic(&mut app, "regex_tester");
    app.toolkit.simple.fields[0].set_text(r"\d+");
    app.simple_field_edited();
    app.toolkit.simple.fields[1].set_text("NUM");
    app.simple_field_edited();
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleToggle(0));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    app.run(winc_editor::Command::Insert("abc 123 456".into()));
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    app.toolkit_flush_prefs();

    let saved = app.toolkit.regex_session.clone();
    assert_eq!(saved.pattern, r"\d+");
    assert_eq!(saved.flags, "gi");
    assert_eq!(saved.test_text, "abc 123 456");
    assert_eq!(saved.substitution, "NUM");
    assert_eq!(saved.mode, "substitution");

    let mut restored = toolkit_app();
    restored.toolkit.prefs_path = Some(prefs);
    restored.toolkit_load_prefs();
    open_generic(&mut restored, "regex_tester");
    paint(&mut restored);
    assert_eq!(restored.toolkit.simple.fields[0].text(), r"\d+");
    assert_eq!(restored.toolkit.simple.fields[1].text(), "NUM");
    assert!(restored.toolkit.simple.toggles[0], "i 标志应恢复");
    assert!(!restored.toolkit.simple.toggles[1], "m 标志保持关闭");
    assert_eq!(restored.toolkit.simple.choices[0], 1, "替换模式应恢复");
    let input = restored.toolkit.generic.input.expect("输入文档");
    assert_eq!(text(&restored, input), "abc 123 456");
}

#[test]
fn markdown_tool_wysiwyg_editor_opens_live_editable_preview() {
    let mut app = toolkit_app();
    open_generic(&mut app, "markdown_editor");
    app.run(winc_editor::Command::Insert(
        "# Title\n\nhello world\n".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(0));
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);
    let doc = app.editor.active().expect("编辑器文档");
    assert_eq!(
        doc.preview_mode(),
        winc_editor::PreviewMode::Preview,
        "所见即所得入口打开仅预览模式"
    );
    assert!(app.markdown_live(), "仅预览的 Markdown 文档应可编辑");
    let content = app
        .editor
        .active()
        .expect("文档")
        .text()
        .rope()
        .unwrap()
        .to_string();
    let start = content.find("hello").expect("正文");
    let char_start = content[..start].chars().count();
    app.editor.active_mut().unwrap().selection = winc_core::Selection::point(char_start + 5);
    app.start_live_editing();
    app.wait_for_markdown();
    paint(&mut app);
    assert!(app.live_editing());
    app.insert_typed_text("X".into());
    let after = app
        .editor
        .active()
        .expect("文档")
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert_eq!(after, "# Title\n\nhelloX world\n");
}

#[test]
fn xml_xsd_tester_validates_with_line_numbers_and_limits() {
    let dir = tempfile::tempdir().expect("临时目录");
    let schema = dir.path().join("qty.xsd");
    std::fs::write(
        &schema,
        r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="qty" type="xs:positiveInteger"/></xs:schema>"#,
    )
    .expect("写 XSD");
    let mut app = toolkit_app();
    open_generic(&mut app, "xml_xsd_tester");
    app.toolkit.simple.fields[0].set_text(schema.to_str().expect("路径"));
    app.run(winc_editor::Command::Insert("<qty>5</qty>".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("XSD 输出");
    assert!(text(&app, output).contains("XML is valid"));

    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("<qty>0</qty>".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let report = text(&app, output);
    assert!(report.contains("is invalid"), "{report}");
    assert!(report.contains("L1:"), "{report}");

    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("<qty>".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let report = text(&app, output);
    assert!(report.contains("XML format error at L1:C"), "{report}");
}

#[test]
fn qrcode_generate_options_control_ec_and_scale_visibility() {
    let dir = tempfile::tempdir().expect("临时目录");
    let mut app = toolkit_app();
    open_generic(&mut app, "qrcode_tool");
    assert!(
        !has_hit(&app, ToolkitHit::SimpleOption(1, 0)),
        "扫描模式隐藏纠错等级"
    );
    press(&mut app, ToolkitHit::SimpleOption(0, 0));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleOption(1, 0)));
    assert!(has_hit(&app, ToolkitHit::SimpleOption(2, 2)));
    assert_eq!(app.toolkit.simple.choices[1], 1, "默认 M 级");
    assert_eq!(app.toolkit.simple.choices[2], 2, "默认 8px 模块");
    press(&mut app, ToolkitHit::SimpleOption(1, 3));
    press(&mut app, ToolkitHit::SimpleOption(2, 0));
    paint(&mut app);
    app.run(winc_editor::Command::Insert("ec h scale 4".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    let output = app.toolkit.generic.output.expect("二维码输出");
    assert!(text(&app, output).contains("<svg"));

    let path = dir.path().join("qr-h.png");
    app.toolkit_file_saved(&path);
    let bytes = std::fs::read(&path).expect("读取 PNG");
    assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
    let decoded =
        winc_toolkit::utility_tools::qrcode_scan(path.to_str().expect("路径")).expect("扫描 PNG");
    assert_eq!(decoded, "ec h scale 4");

    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    assert!(!has_hit(&app, ToolkitHit::SimpleOption(1, 0)));
    assert!(!has_hit(&app, ToolkitHit::SimpleOption(2, 2)));
}

#[test]
fn video_to_gif_exposes_range_fields_and_validates_bounds() {
    let mut app = toolkit_app();
    open_generic(&mut app, "video_to_gif");
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::SimpleField(3)),
        "开始时间字段可见"
    );
    assert!(
        has_hit(&app, ToolkitHit::SimpleField(4)),
        "结束时间字段可见"
    );
    app.toolkit.simple.fields[0].set_text("missing.gif");
    app.toolkit.simple.fields[3].set_text("2");
    app.toolkit.simple.fields[4].set_text("1");
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("end time must be greater than start time"));

    // 非 GIF 视频先做范围校验，再进入系统解码。
    app.toolkit.simple.fields[0].set_text("missing.mp4");
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(text(&app, output).contains("end time must be greater than start time"));
}

#[test]
fn folder_analyzer_scan_reports_categories_and_text_metrics() {
    let dir = tempfile::tempdir().expect("临时目录");
    std::fs::write(dir.path().join("note.md"), "你好世界 hello\n").expect("write");
    std::fs::write(dir.path().join("app.rs"), "fn main() {}\n").expect("write");
    let mut app = toolkit_app();
    open_generic(&mut app, "folder_analyzer");
    app.toolkit_file_opened(dir.path());
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let report = text(&app, output);
    assert!(report.contains("Files: 2"), "{report}");
    assert!(report.contains("Categories:"), "{report}");
    assert!(report.contains("Code: 1"), "{report}");
    assert!(report.contains("Document: 1"), "{report}");
    assert!(report.contains("Text metrics:"), "{report}");
    assert!(
        report.contains(".md: 1 files, 1 lines, 5 words, 10 chars"),
        "{report}"
    );
}

#[test]
fn duplicate_detector_substring_table_shows_original_lines() {
    let mut app = toolkit_app();
    open_generic(&mut app, "duplicate_detector");
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    app.toolkit.simple.fields[0].set_text("2");
    app.toolkit.simple.fields[1].set_text("2");
    app.run(winc_editor::Command::Insert("xa12\nxb12\nxc34".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    let report = text(&app, output);
    assert!(report.contains("xa12\t2"), "{report}");
    assert!(report.contains("xc34\t1"), "{report}");
}

#[test]
fn image_tool_action_opens_converted_result_in_editor_preview() {
    let dir = tempfile::tempdir().expect("临时目录");
    let source = dir.path().join("in.png");
    let png = winc_toolkit::utility_tools::qrcode_png("img", 48).expect("png");
    std::fs::write(&source, png).expect("write png");
    let mut app = toolkit_app();
    open_generic(&mut app, "image_converter");
    app.toolkit.simple.fields[1].set_text("16");
    app.toolkit_file_opened(&source);
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(0)));
    press(&mut app, ToolkitHit::SimpleAction(0));
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);
    let path = app
        .editor
        .active()
        .and_then(|doc| doc.path.clone().or_else(|| doc.opened_path.clone()))
        .expect("预览文档路径");
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some("in-converted.png")
    );
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn pdf_editor_exports_page_images_with_range_format_and_scale() {
    let dir = tempfile::tempdir().expect("临时目录");
    let source = dir.path().join("doc.pdf");
    std::fs::write(&source, super::pdf_preview::minimal_pdf()).expect("写 PDF");
    let mut app = toolkit_app();
    open_generic(&mut app, "pdf_editor");
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::SimpleAction(0)),
        "打开预览动作保留"
    );
    assert!(
        has_hit(&app, ToolkitHit::SimpleAction(1)),
        "导出页面图片动作"
    );
    app.toolkit.simple.fields[0].set_text(source.to_str().expect("路径"));
    app.toolkit.simple.fields[1].set_text("1");
    app.toolkit.simple.fields[2].set_text("0.5");
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("PDF 输出文档");
    let report = text(&app, output);
    assert!(report.contains("Exported: 1 image(s)"), "{report}");
    let png = dir.path().join("doc-page-1.png");
    let bytes = std::fs::read(&png).expect("读取 PNG");
    assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));

    // JPEG 格式与越界页范围。
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    let jpg = dir.path().join("doc-page-1.jpg");
    let bytes = std::fs::read(&jpg).expect("读取 JPEG");
    assert!(bytes.starts_with(&[0xFF, 0xD8]));

    // 越界页号按 qraft 口径截断到末页，而不是报错。
    app.toolkit.simple.fields[1].set_text("2");
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    let report = text(&app, output);
    assert!(report.contains("Exported: 1 image(s)"), "{report}");
    assert!(report.contains("doc-page-1.jpg"), "{report}");
}

#[test]
fn xml_xsd_tester_supports_inline_xsd_and_wellformed_only() {
    let schema = r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="qty" type="xs:positiveInteger"/></xs:schema>"#;
    let mut app = toolkit_app();
    open_generic(&mut app, "xml_xsd_tester");
    app.run(winc_editor::Command::Insert(format!(
        "<qty>5</qty>\n---\n{schema}"
    )));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("XSD 输出");
    assert!(text(&app, output).contains("XML is valid"));

    // 仅 XML（无 XSD 路径、无分隔符）做良构性检查。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("<qty>5</qty>".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(text(&app, output).contains("XML is well-formed"));

    // 内联 XSD 不合法时给出 XSD 格式错误。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert(
        "<qty>5</qty>\n---\n<xs:schema".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(text(&app, output).contains("XSD format error"));
}

#[test]
fn image_and_png_tools_support_batch_paths_and_multi_drop() {
    let dir = tempfile::tempdir().expect("临时目录");
    let first = dir.path().join("a.png");
    let second = dir.path().join("b.png");
    std::fs::write(
        &first,
        winc_toolkit::utility_tools::qrcode_png("a", 32).expect("png"),
    )
    .expect("write a");
    std::fs::write(
        &second,
        winc_toolkit::utility_tools::qrcode_png("b", 32).expect("png"),
    )
    .expect("write b");
    let batch = format!("{};{}", first.to_string_lossy(), second.to_string_lossy());

    let mut app = toolkit_app();
    open_generic(&mut app, "image_converter");
    app.toolkit.simple.fields[0].set_text(&batch);
    app.toolkit.simple.fields[1].set_text("8");
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("图像输出");
    let report = text(&app, output);
    assert!(report.contains("Batch: 2 done, 0 failed"), "{report}");
    assert!(dir.path().join("a-converted.png").exists());
    assert!(dir.path().join("b-converted.png").exists());

    let mut app = toolkit_app();
    open_generic(&mut app, "png_compressor");
    app.toolkit.simple.fields[0].set_text(&batch);
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("PNG 输出");
    let report = text(&app, output);
    assert!(report.contains("Batch: 2 done, 0 failed"), "{report}");
    assert!(dir.path().join("a.min.png").exists());
    assert!(dir.path().join("b.min.png").exists());

    // 多文件拖放到工具页写入批量队列并执行。
    let mut app = toolkit_app();
    open_generic(&mut app, "image_converter");
    paint(&mut app);
    let center = (
        app.layout.editor.x + app.layout.editor.w / 2.0,
        app.layout.editor.y + app.layout.editor.h / 2.0,
    );
    assert!(app.toolkit_drop_files(&[first.clone(), second.clone()], center.0, center.1));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("批量拖放输出");
    assert!(text(&app, output).contains("Batch: 2 done, 0 failed"));
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn pdf_editor_extracts_pages_and_merges_documents() {
    let dir = tempfile::tempdir().expect("临时目录");
    let first = dir.path().join("a.pdf");
    let second = dir.path().join("b.pdf");
    std::fs::write(&first, super::pdf_preview::minimal_pdf()).expect("write a");
    std::fs::write(&second, super::pdf_preview::minimal_pdf()).expect("write b");
    let mut app = toolkit_app();
    open_generic(&mut app, "pdf_editor");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(2)), "提取页面动作");
    assert!(has_hit(&app, ToolkitHit::SimpleAction(3)), "合并 PDF 动作");
    let output = app.toolkit.generic.output.expect("PDF 输出文档");

    // 提取页面（默认输出到源文件旁）。
    app.toolkit.simple.fields[0].set_text(first.to_str().expect("path"));
    app.toolkit.simple.fields[1].set_text("1");
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(2));
    paint(&mut app);
    let report = text(&app, output);
    assert!(report.contains("Extracted: 1 page(s)"), "{report}");
    let extracted = dir.path().join("a-extracted.pdf");
    assert!(extracted.exists());
    let doc = winc_preview::pdf::Document::open(&extracted).expect("open extracted");
    assert_eq!(doc.pages().len(), 1);

    // 合并多份文档。
    let merged_input = format!("{};{}", first.to_string_lossy(), second.to_string_lossy());
    app.toolkit.simple.fields[0].set_text(&merged_input);
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(3));
    paint(&mut app);
    let report = text(&app, output);
    assert!(report.contains("Merged: 2 file(s)"), "{report}");
    let merged = dir.path().join("merged.pdf");
    assert!(merged.exists());
    let doc = winc_preview::pdf::Document::open(&merged).expect("open merged");
    assert_eq!(doc.pages().len(), 2);

    // 少于两个文件报错。
    app.toolkit.simple.fields[0].set_text(first.to_str().expect("path"));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(3));
    paint(&mut app);
    assert!(text(&app, output).contains("at least two PDF"));
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn pdf_editor_reads_forms_and_writes_annotations() {
    let dir = tempfile::tempdir().expect("临时目录");
    let source = dir.path().join("doc.pdf");
    std::fs::write(&source, super::pdf_preview::minimal_pdf()).expect("write pdf");
    let mut app = toolkit_app();
    open_generic(&mut app, "pdf_editor");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(4)));
    assert!(has_hit(&app, ToolkitHit::SimpleAction(5)));
    assert!(has_hit(&app, ToolkitHit::SimpleAction(6)));
    app.toolkit.simple.fields[0].set_text(source.to_str().expect("path"));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(4));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("PDF 输出文档");
    assert_eq!(text(&app, output), "No form fields");

    app.toolkit.simple.fields[5].set_text(
        r#"[{"kind":"text","page":1,"x":0.1,"y":0.1,"text":"Hello"},{"kind":"highlight","page":1,"x":0.2,"y":0.2,"width":0.3,"height":0.05}]"#,
    );
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(6));
    paint(&mut app);
    let report = text(&app, output);
    assert!(report.contains("Annotations: 2"), "{report}");
    let annotated = dir.path().join("doc-annotated.pdf");
    assert!(annotated.exists());
    let bytes = std::fs::read(&annotated).expect("read annotated");
    assert!(bytes.starts_with(b"%PDF-"));

    // 非法标注 JSON 报错。
    app.toolkit.simple.fields[5].set_text("not json");
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(6));
    paint(&mut app);
    assert!(text(&app, output).contains("invalid overlay JSON"));
}

#[test]
fn markdown_live_split_editor_opens_new_tabs() {
    let mut app = toolkit_app();
    open_generic(&mut app, "markdown_editor");
    app.run(winc_editor::Command::Insert("# One".into()));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(1)));
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);
    assert_eq!(
        app.editor.active().expect("编辑器文档").preview_mode(),
        winc_editor::PreviewMode::Split
    );
    let first_tabs = app.editor.tabs().len();

    // 再次打开工具并分栏编辑：在新标签中打开，保留原标签（原生多 Tab）。
    open_generic(&mut app, "markdown_editor");
    app.run(winc_editor::Command::Insert("## Two".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    assert_eq!(app.editor.tabs().len(), first_tabs + 1);
    assert_eq!(
        app.editor.active().expect("编辑器文档").preview_mode(),
        winc_editor::PreviewMode::Split
    );
}

#[test]
fn markdown_actions_copy_export_and_print() {
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().expect("临时目录");
    let mut app = toolkit_app();
    open_generic(&mut app, "markdown_editor");
    app.run(winc_editor::Command::Insert(
        "# Print Me\n\n**bold** body".into(),
    ));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    paint(&mut app);
    for action in 8..=12 {
        assert!(
            has_hit(&app, ToolkitHit::SimpleAction(action)),
            "缺少 Markdown 动作 {action}"
        );
    }

    // 复制富文本：纯文本回退与 HTML 同时写入剪贴板。
    press(&mut app, ToolkitHit::SimpleAction(8));
    paint(&mut app);
    assert!(app.clipboard_text().unwrap().contains("Print Me"));
    let html = app.clipboard.copied_html.clone().expect("富文本 HTML");
    assert!(html.contains(">Print Me</h1>"), "{html}");
    assert!(html.contains(">bold</strong>"), "{html}");

    // 复制 HTML 源码：只写纯文本。
    press(&mut app, ToolkitHit::SimpleAction(9));
    paint(&mut app);
    let source = app.clipboard_text().unwrap();
    assert!(source.contains(">Print Me</h1>"), "{source}");
    assert!(app.clipboard.copied_html.is_none());

    // 导出 HTML：写出独立 HTML 文档，不改变文档路径。
    press(&mut app, ToolkitHit::SimpleAction(10));
    paint(&mut app);
    let html_path = dir.path().join("out.html");
    app.on_picked(
        crate::app::Pick::ToolkitSave {
            name: "Print Me.html".into(),
        },
        Some(html_path.clone()),
    );
    let exported = std::fs::read_to_string(&html_path).unwrap();
    assert!(exported.contains("<!DOCTYPE html>"), "{exported}");
    assert!(exported.contains(">Print Me</h1>"), "{exported}");
    assert!(app.toolkit.markdown_docs[0].path.is_none());

    // 导出 Markdown：写出正文，不改变文档路径与脏状态。
    press(&mut app, ToolkitHit::SimpleAction(11));
    paint(&mut app);
    let md_path = dir.path().join("out.md");
    app.on_picked(
        crate::app::Pick::ToolkitSave {
            name: "Print Me.md".into(),
        },
        Some(md_path.clone()),
    );
    assert_eq!(
        std::fs::read_to_string(&md_path).unwrap(),
        "# Print Me\n\n**bold** body"
    );
    assert!(app.toolkit.markdown_docs[0].is_dirty());

    // 打印：写出带自动打印脚本的独立 HTML，并在浏览器中打开。
    press(&mut app, ToolkitHit::SimpleAction(12));
    paint(&mut app);
    let print_path = std::env::temp_dir()
        .join("winc-print")
        .join("markdown-print.html");
    let printed = std::fs::read_to_string(&print_path).unwrap();
    assert!(printed.contains("window.print()"), "{printed}");
    assert!(printed.contains(">Print Me</h1>"), "{printed}");
}

#[test]
fn office_editor_exports_xlsx_and_docx() {
    let dir = tempfile::tempdir().expect("临时目录");

    let table = winc_preview::table::Table {
        sheets: vec![winc_preview::table::read_delimited(
            "name,qty\nalpha,2",
            false,
        )],
    };
    let xlsx_bytes = winc_preview::table::write_xlsx(&table).expect("write xlsx");
    let xlsx_path = dir.path().join("in.xlsx");
    std::fs::write(&xlsx_path, xlsx_bytes).expect("write xlsx");
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(1)));
    assert!(has_hit(&app, ToolkitHit::SimpleAction(2)));
    app.toolkit_file_opened(&xlsx_path);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Office 输出");
    assert!(text(&app, output).contains("alpha"));
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    let report = text(&app, output);
    assert!(report.contains("Sheets: 1"), "{report}");
    let exported = dir.path().join("in-export.xlsx");
    assert!(exported.exists());
    let reloaded = winc_preview::table::load_workbook(&exported).expect("reload xlsx");
    let rows: Vec<String> = reloaded.sheets[0].row(1).map(str::to_owned).collect();
    assert_eq!(rows, vec!["alpha".to_owned(), "2".to_owned()]);

    let docx_bytes = winc_preview::docx::write_docx_from_markdown("# Title\n\nBody").expect("docx");
    let docx_path = dir.path().join("in.docx");
    std::fs::write(&docx_path, docx_bytes).expect("write docx");
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&docx_path);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Office 输出");
    let markdown = text(&app, output);
    assert!(markdown.contains("Title"), "{markdown}");
    assert!(markdown.contains("Body"), "{markdown}");
    press(&mut app, ToolkitHit::SimpleAction(2));
    paint(&mut app);
    let report = text(&app, output);
    assert!(report.contains("Saved:"), "{report}");
    let exported = dir.path().join("in-export.docx");
    assert!(exported.exists());
    let converted = winc_preview::docx::load(&exported).expect("reload docx");
    assert!(converted.markdown.contains("Title"));
    assert!(converted.markdown.contains("Body"));
}

#[test]
fn office_xlsx_grid_edits_cells_switches_sheets_and_exports() {
    use crate::app::toolkit::SimplePreview;

    let dir = tempfile::tempdir().expect("临时目录");
    let table = winc_preview::table::Table {
        sheets: vec![
            winc_preview::table::Sheet::from_rows(
                "Data",
                &[
                    vec!["name".into(), "qty".into()],
                    vec!["alpha".into(), "2".into()],
                ],
            ),
            winc_preview::table::Sheet::from_rows("Other", &[vec!["x".into()], vec!["1".into()]]),
        ],
    };
    let xlsx = dir.path().join("book.xlsx");
    std::fs::write(
        &xlsx,
        winc_preview::table::write_xlsx(&table).expect("write xlsx"),
    )
    .expect("write book");
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&xlsx);
    paint(&mut app);
    match app.toolkit.simple_preview.as_ref() {
        Some(SimplePreview::Workbook(workbook)) => {
            assert_eq!(workbook.sheets.len(), 2);
            assert_eq!(workbook.active, 0);
            assert!(!workbook.read_only);
            assert_eq!(workbook.sheets[0].rows[1][1], "2");
        }
        other => panic!("应显示工作簿网格，实际为 {other:?}"),
    }
    assert!(has_hit(&app, ToolkitHit::WorkbookSheet(0)));
    assert!(has_hit(&app, ToolkitHit::WorkbookSheet(1)));
    assert!(has_hit(&app, ToolkitHit::WorkbookCell(1, 1)));

    // 切换工作表后保持选择空态，切回原表。
    press(&mut app, ToolkitHit::WorkbookSheet(1));
    paint(&mut app);
    match app.toolkit.simple_preview.as_ref() {
        Some(SimplePreview::Workbook(workbook)) => assert_eq!(workbook.active, 1),
        other => panic!("应仍为工作簿网格：{other:?}"),
    }
    assert!(has_hit(&app, ToolkitHit::WorkbookCell(1, 0)));
    assert!(!has_hit(&app, ToolkitHit::WorkbookCell(1, 1)));
    press(&mut app, ToolkitHit::WorkbookSheet(0));
    paint(&mut app);

    // 点击单元格开始编辑，输入即时写回输出 TSV 与预览模型。
    press(&mut app, ToolkitHit::WorkbookCell(1, 1));
    paint(&mut app);
    assert_eq!(app.focus, Focus::ToolkitCell);
    assert!(app.toolkit.workbook_edit.is_some());
    app.edit_field(|field| {
        field.select_all();
        field.insert("9")
    });
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Office 输出");
    assert!(
        text(&app, output).contains("alpha\t9"),
        "{}",
        text(&app, output)
    );
    match app.toolkit.simple_preview.as_ref() {
        Some(SimplePreview::Workbook(workbook)) => {
            assert_eq!(workbook.sheets[0].rows[1][1], "9");
        }
        other => panic!("应仍为工作簿网格：{other:?}"),
    }
    app.workbook_commit_edit(None);
    paint(&mut app);
    assert!(app.toolkit.workbook_edit.is_none());
    assert_eq!(app.focus, Focus::Editor);

    // 再次编辑后 Esc 取消恢复原值。
    press(&mut app, ToolkitHit::WorkbookCell(1, 1));
    paint(&mut app);
    app.edit_field(|field| {
        field.select_all();
        field.insert("77")
    });
    paint(&mut app);
    assert!(text(&app, output).contains("alpha\t77"));
    app.workbook_cancel_edit();
    paint(&mut app);
    assert!(text(&app, output).contains("alpha\t9"));
    assert!(app.toolkit.workbook_edit.is_none());

    // 切换工作表后编辑仍在，导出 xlsx 读取新值。
    press(&mut app, ToolkitHit::WorkbookSheet(1));
    paint(&mut app);
    press(&mut app, ToolkitHit::WorkbookSheet(0));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    let exported =
        winc_preview::table::load_workbook(&dir.path().join("book-export.xlsx")).expect("reload");
    let rows: Vec<String> = exported.sheets[0].row(1).map(str::to_owned).collect();
    assert_eq!(rows, vec!["alpha".to_owned(), "9".to_owned()]);
    let other: Vec<String> = exported.sheets[1].row(0).map(str::to_owned).collect();
    assert_eq!(other, vec!["x".to_owned()]);

    // 超出 100 列的表格只读：仍可选中但不能编辑。
    let wide = winc_preview::table::Table {
        sheets: vec![winc_preview::table::Sheet::from_rows(
            "Wide",
            &[vec!["v".into(); 101]],
        )],
    };
    let wide_path = dir.path().join("wide.xlsx");
    std::fs::write(
        &wide_path,
        winc_preview::table::write_xlsx(&wide).expect("write wide"),
    )
    .expect("write wide");
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&wide_path);
    paint(&mut app);
    match app.toolkit.simple_preview.as_ref() {
        Some(SimplePreview::Workbook(workbook)) => assert!(workbook.read_only),
        other => panic!("应显示只读工作簿网格：{other:?}"),
    }
    press(&mut app, ToolkitHit::WorkbookCell(0, 0));
    paint(&mut app);
    assert!(app.toolkit.workbook_edit.is_none());
    assert_eq!(app.toolkit.workbook_selected, Some((0, 0)));
}

#[test]
fn office_editor_output_is_editable_and_writes_back_changes() {
    let dir = tempfile::tempdir().expect("临时目录");
    let table = winc_preview::table::Table {
        sheets: vec![winc_preview::table::Sheet::from_rows(
            "Data",
            &[
                vec!["name".into(), "qty".into()],
                vec!["alpha".into(), "2".into()],
            ],
        )],
    };
    let xlsx = dir.path().join("book.xlsx");
    std::fs::write(
        &xlsx,
        winc_preview::table::write_xlsx(&table).expect("xlsx"),
    )
    .expect("write xlsx");
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&xlsx);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Office 输出");
    assert!(
        !app.editor.document(output).expect("输出文档").readonly,
        "Office 输出应可编辑"
    );
    assert!(text(&app, output).contains("alpha"));
    focus_tool_doc(&mut app, output);
    app.set_focus(Focus::Editor);
    app.run(Command::SelectAll);
    app.run(Command::Insert(
        "## Data\nname\tqty\nalpha\t9\nbeta\t3\n".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    let report = text(&app, output);
    assert!(report.contains("Saved:"), "{report}");
    let exported = winc_preview::table::load_workbook(&dir.path().join("book-export.xlsx"))
        .expect("reload exported xlsx");
    assert_eq!(exported.sheets[0].name, "Data");
    let rows: Vec<String> = exported.sheets[0].row(1).map(str::to_owned).collect();
    assert_eq!(rows, vec!["alpha".to_owned(), "9".to_owned()]);
    let rows: Vec<String> = exported.sheets[0].row(2).map(str::to_owned).collect();
    assert_eq!(rows, vec!["beta".to_owned(), "3".to_owned()]);

    // 保存回原文件：同样以可编辑输出为准，而不是无改动地复制原工作簿。
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&xlsx);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Office 输出");
    focus_tool_doc(&mut app, output);
    app.set_focus(Focus::Editor);
    app.run(Command::SelectAll);
    app.run(Command::Insert(
        "## Data\nname\tqty\nalpha\t7\nbeta\t3\n".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(3));
    paint(&mut app);
    assert!(text(&app, output).contains("Saved in place"));
    let reloaded = winc_preview::table::load_workbook(&xlsx).expect("reload xlsx");
    let rows: Vec<String> = reloaded.sheets[0].row(1).map(str::to_owned).collect();
    assert_eq!(rows, vec!["alpha".to_owned(), "7".to_owned()]);

    // docx：编辑 Markdown 输出后保存回原文件，正文段落随输出更新。
    let docx = dir.path().join("note.docx");
    std::fs::write(
        &docx,
        winc_preview::docx::write_docx_from_markdown("# Title\n\nBody").expect("docx"),
    )
    .expect("write docx");
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&docx);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Office 输出");
    assert!(text(&app, output).contains("Body"));
    focus_tool_doc(&mut app, output);
    app.set_focus(Focus::Editor);
    app.run(Command::SelectAll);
    app.run(Command::Insert("# Title\n\nChanged body".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(3));
    paint(&mut app);
    assert!(text(&app, output).contains("Saved in place"));
    let converted = winc_preview::docx::load(&docx).expect("reload docx");
    assert!(
        converted.markdown.contains("Changed body"),
        "{}",
        converted.markdown
    );
}

#[test]
fn generic_long_task_shows_cancel_action_and_sets_flag() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut app = toolkit_app();
    open_generic(&mut app, "folder_analyzer");
    let flag = Arc::new(AtomicBool::new(false));
    app.toolkit.simple_cancel = Some(Arc::clone(&flag));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleCancel));
    press(&mut app, ToolkitHit::SimpleCancel);
    assert!(flag.load(Ordering::Relaxed));
    app.toolkit.simple_cancel = None;
    paint(&mut app);
    assert!(!has_hit(&app, ToolkitHit::SimpleCancel));
}

#[test]
fn markdown_standalone_dark_theme_option_and_paste_action_present() {
    let mut app = toolkit_app();
    open_generic(&mut app, "markdown_editor");
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::SimpleAction(2)),
        "粘贴图片资源动作"
    );
    assert!(
        !has_hit(&app, ToolkitHit::SimpleOption(1, 1)),
        "片段模式隐藏主题"
    );
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleOption(1, 1)));
    press(&mut app, ToolkitHit::SimpleOption(1, 1));
    app.run(winc_editor::Command::Insert("# Hi".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Markdown 输出");
    let html = text(&app, output);
    assert!(html.contains("class=\"dark\""), "{html}");
    assert!(html.contains("background:#0d1117"), "{html}");
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn pdf_editor_saves_form_and_annotations_in_place() {
    let dir = tempfile::tempdir().expect("临时目录");
    let source = dir.path().join("doc.pdf");
    std::fs::write(&source, super::pdf_preview::minimal_pdf()).expect("write pdf");
    let before = std::fs::metadata(&source).expect("meta").len();
    let mut app = toolkit_app();
    open_generic(&mut app, "pdf_editor");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(7)), "写回原文件动作");
    app.toolkit.simple.fields[0].set_text(source.to_str().expect("path"));
    app.toolkit.simple.fields[5]
        .set_text(r#"[{"kind":"highlight","page":1,"x":0.1,"y":0.1,"width":0.3,"height":0.05}]"#);
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(7));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("PDF 输出文档");
    assert!(
        text(&app, output).contains("Saved in place"),
        "{}",
        text(&app, output)
    );
    let after = std::fs::metadata(&source).expect("meta").len();
    assert_ne!(before, after, "原文件应被覆盖写入新内容");
    assert!(std::fs::read(&source).expect("bytes").starts_with(b"%PDF-"));
}

#[test]
fn office_editor_saves_xlsx_and_docx_back_in_place() {
    let dir = tempfile::tempdir().expect("临时目录");
    let table = winc_preview::table::Table {
        sheets: vec![winc_preview::table::read_delimited("a,b\n1,2", false)],
    };
    let xlsx = dir.path().join("book.xlsx");
    std::fs::write(
        &xlsx,
        winc_preview::table::write_xlsx(&table).expect("xlsx"),
    )
    .expect("write xlsx");
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&xlsx);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Office 输出");
    assert!(has_hit(&app, ToolkitHit::SimpleAction(3)));
    press(&mut app, ToolkitHit::SimpleAction(3));
    paint(&mut app);
    assert!(text(&app, output).contains("Saved in place"));
    let reloaded = winc_preview::table::load_workbook(&xlsx).expect("reload xlsx");
    assert!(reloaded.sheets[0].row(0).any(|cell| cell == "a"));

    let docx = dir.path().join("note.docx");
    std::fs::write(
        &docx,
        winc_preview::docx::write_docx_from_markdown("# Title\n\nBody").expect("docx"),
    )
    .expect("write docx");
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&docx);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Office 输出");
    press(&mut app, ToolkitHit::SimpleAction(3));
    paint(&mut app);
    assert!(text(&app, output).contains("Saved in place"));
    let converted = winc_preview::docx::load(&docx).expect("reload docx");
    assert!(converted.markdown.contains("Title"));
}

#[test]
fn office_docx_paragraph_mode_edits_and_export_preserves_package() {
    let dir = tempfile::tempdir().expect("临时目录");
    let docx = dir.path().join("note.docx");
    let original = winc_preview::docx::write_docx_from_markdown("# Title\n\nBody").expect("docx");
    std::fs::write(&docx, &original).expect("write docx");

    // 未修改直接保存：原包保持不变（不会把多 run 样式压平）。
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&docx);
    paint(&mut app);
    assert!(
        matches!(
            app.toolkit.simple_preview,
            Some(crate::app::toolkit::SimplePreview::Docx)
        ) && app
            .toolkit
            .docx_pages
            .as_ref()
            .is_some_and(|pages| !pages.pages.is_empty()),
        "docx 应显示分页预览"
    );
    let output = app.toolkit.generic.output.expect("Office 输出");
    assert!(has_hit(&app, ToolkitHit::SimpleAction(4)), "编辑段落动作");
    press(&mut app, ToolkitHit::SimpleAction(3));
    paint(&mut app);
    assert_eq!(std::fs::read(&docx).expect("read"), original);

    // 进入段落模式：输出每行一个真实段落。
    press(&mut app, ToolkitHit::SimpleAction(4));
    paint(&mut app);
    let expected = winc_preview::docx::extract_paragraphs(&original)
        .expect("extract")
        .join("\n");
    assert_eq!(text(&app, output), expected);
    focus_tool_doc(&mut app, output);
    app.set_focus(Focus::Editor);
    app.run(Command::SelectAll);
    app.run(Command::Insert("Title\n\nChanged body".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(3));
    paint(&mut app);
    assert!(text(&app, output).contains("Saved in place"));
    let paragraphs = winc_preview::docx::extract_paragraphs(&std::fs::read(&docx).expect("read"))
        .expect("extract");
    assert_eq!(paragraphs, vec!["Title", "", "Changed body"]);

    // 导出 docx 同样改写原包，而非生成最小包。
    press(&mut app, ToolkitHit::SimpleAction(4));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(4));
    paint(&mut app);
    focus_tool_doc(&mut app, output);
    app.set_focus(Focus::Editor);
    app.run(Command::SelectAll);
    app.run(Command::Insert("Title\n\nExported body".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(2));
    paint(&mut app);
    let exported = dir.path().join("note-export.docx");
    let exported_paragraphs =
        winc_preview::docx::extract_paragraphs(&std::fs::read(&exported).expect("read"))
            .expect("extract exported");
    assert_eq!(exported_paragraphs, vec!["Title", "", "Exported body"]);
}

#[test]
fn office_legacy_xlsx_merge_and_pptx_preview() {
    use crate::app::toolkit::SimplePreview;

    // 旧格式：本地化转换指引（不再返回英文单行）。
    let dir = tempfile::tempdir().expect("临时目录");
    let legacy = dir.path().join("old.doc");
    std::fs::write(&legacy, b"legacy").expect("write legacy");
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&legacy);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("Office 输出");
    let guide = text(&app, output);
    assert!(guide.contains("docx / xlsx / pptx"), "{guide}");
    assert!(!guide.contains("Legacy Office format"), "{guide}");

    // xlsx 合并单元格：预览携带合并区域，锚点格子跨列登记命中。
    let area = winc_preview::table::Area {
        top: 0,
        left: 0,
        bottom: 0,
        right: 1,
    };
    let mut sheet = winc_preview::table::Sheet::from_rows(
        "Data",
        &[
            vec!["merged".into(), String::new()],
            vec!["a".into(), "b".into()],
        ],
    );
    sheet.set_merges(vec![area]);
    let xlsx = dir.path().join("merged.xlsx");
    std::fs::write(
        &xlsx,
        winc_preview::table::write_xlsx(&winc_preview::table::Table {
            sheets: vec![sheet],
        })
        .expect("xlsx"),
    )
    .expect("write xlsx");
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&xlsx);
    paint(&mut app);
    match app.toolkit.simple_preview.as_ref() {
        Some(SimplePreview::Workbook(workbook)) => {
            assert_eq!(workbook.sheets[0].merges, vec![area]);
            assert!(!workbook.edited);
        }
        other => panic!("应显示工作簿网格，实际为 {other:?}"),
    }
    assert!(has_hit(&app, ToolkitHit::WorkbookCell(0, 0)));
    assert!(
        !has_hit(&app, ToolkitHit::WorkbookCell(0, 1)),
        "合并区域覆盖的格子不单独登记"
    );

    // PPTX：工具内幻灯片预览，渲染首页并支持翻页。
    let rels_root = br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#;
    let presentation = br#"<?xml version="1.0" encoding="UTF-8"?><p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/><p:sldId id="257" r:id="rId2"/></p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/></p:presentation>"#;
    let pres_rels = br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/><Relationship Id="rIdT" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/></Relationships>"#;
    let theme = br#"<?xml version="1.0" encoding="UTF-8"?><a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:themeElements><a:clrScheme name="Winc"><a:dk1><a:srgbClr val="1E293B"/></a:dk1><a:lt1><a:srgbClr val="F8FAFC"/></a:lt1><a:accent1><a:srgbClr val="2563EB"/></a:accent1></a:clrScheme></a:themeElements></a:theme>"#;
    let slide = br#"<?xml version="1.0" encoding="UTF-8"?><p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="914400" y="1371600"/><a:ext cx="10363200" cy="1371600"/></a:xfrm></p:spPr><p:txBody><a:p><a:r><a:rPr sz="3200"/><a:t>Slide</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#;
    let pptx = dir.path().join("deck.pptx");
    let bytes = winc_preview::zip::write(&[
        ("_rels/.rels", rels_root, false),
        ("ppt/presentation.xml", presentation, false),
        ("ppt/_rels/presentation.xml.rels", pres_rels, false),
        ("ppt/theme/theme1.xml", theme, false),
        ("ppt/slides/slide1.xml", slide, false),
        ("ppt/slides/slide2.xml", slide, false),
    ])
    .expect("pptx");
    std::fs::write(&pptx, bytes).expect("write pptx");
    let mut app = toolkit_app();
    open_generic(&mut app, "office_editor");
    app.toolkit_file_opened(&pptx);
    paint(&mut app);
    assert!(matches!(
        app.toolkit.simple_preview,
        Some(SimplePreview::Pptx)
    ));
    let workspace = app.toolkit.pptx_workspace.as_ref().expect("PPTX 工作区");
    assert_eq!(workspace.pages.len(), 2);
    assert_eq!(workspace.current, 0);
    assert!(!workspace.rendered.is_empty(), "首页幻灯片应已渲染");
    assert!(has_hit(&app, ToolkitHit::PptxNext));
    assert!(!has_hit(&app, ToolkitHit::PptxPrev));
    press(&mut app, ToolkitHit::PptxNext);
    paint(&mut app);
    assert_eq!(
        app.toolkit
            .pptx_workspace
            .as_ref()
            .expect("workspace")
            .current,
        1
    );
    assert!(has_hit(&app, ToolkitHit::PptxPrev));
    assert!(!has_hit(&app, ToolkitHit::PptxNext));
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn pdf_workspace_renders_places_annotations_and_confirms_close() {
    use crate::app::toolkit::{PdfMode, SimplePreview};

    let dir = tempfile::tempdir().expect("临时目录");
    let source = dir.path().join("doc.pdf");
    std::fs::write(&source, super::pdf_preview::minimal_pdf()).expect("write pdf");
    let mut app = toolkit_app();
    open_generic(&mut app, "pdf_editor");
    app.toolkit_file_opened(&source);
    paint(&mut app);
    assert!(matches!(
        app.toolkit.simple_preview,
        Some(SimplePreview::Pdf)
    ));
    let workspace = app.toolkit.pdf_workspace.as_ref().expect("PDF 工作区");
    assert_eq!(workspace.pages.len(), 1);
    assert!(!workspace.rendered.is_empty(), "首页应已渲染缓存");
    let page_rect = workspace.page_rects[0];

    // 文本模式：输入标注文字并点击页面放置（归一化坐标）。
    press(&mut app, ToolkitHit::PdfMode(PdfMode::Text));
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::PdfInput),
        "文本模式应显示文字输入框"
    );
    app.toolkit
        .pdf_workspace
        .as_mut()
        .expect("workspace")
        .pending_text
        .set_text("Note here");
    paint(&mut app);
    click(
        &mut app,
        (
            page_rect.x + page_rect.w * 0.4,
            page_rect.y + page_rect.h * 0.3,
        ),
    );
    paint(&mut app);
    let workspace = app.toolkit.pdf_workspace.as_ref().expect("workspace");
    assert_eq!(workspace.overlays.len(), 1);
    assert_eq!(
        workspace.overlays[0].kind,
        winc_toolkit::pdf_overlay::OverlayKind::Text
    );
    assert_eq!(workspace.overlays[0].text, "Note here");
    assert!(workspace.overlays[0].x > 0.2 && workspace.overlays[0].x < 0.6);
    assert!(app.toolkit.simple.fields[5].text().contains("Note here"));
    assert!(app.toolkit.simple_file_tabs["pdf_editor"].tabs[0].dirty);

    // 删除标注。
    assert!(has_hit(&app, ToolkitHit::PdfOverlayRemove(0)));
    press(&mut app, ToolkitHit::PdfOverlayRemove(0));
    paint(&mut app);
    assert!(
        app.toolkit
            .pdf_workspace
            .as_ref()
            .expect("workspace")
            .overlays
            .is_empty()
    );

    // 高亮模式点击放置并保存回原文件。
    press(&mut app, ToolkitHit::PdfMode(PdfMode::Highlight));
    paint(&mut app);
    click(
        &mut app,
        (
            page_rect.x + page_rect.w * 0.5,
            page_rect.y + page_rect.h * 0.5,
        ),
    );
    paint(&mut app);
    assert_eq!(
        app.toolkit
            .pdf_workspace
            .as_ref()
            .expect("workspace")
            .overlays
            .len(),
        1
    );
    assert!(has_hit(&app, ToolkitHit::PdfSave));
    press(&mut app, ToolkitHit::PdfSave);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("PDF 输出");
    assert!(text(&app, output).contains("Saved in place"));
    assert!(!app.toolkit.simple_file_tabs["pdf_editor"].tabs[0].dirty);

    // 再次修改后关闭标签：弹出保存 / 不保存 / 取消确认框，选择不保存关闭。
    press(&mut app, ToolkitHit::PdfMode(PdfMode::Strike));
    paint(&mut app);
    click(
        &mut app,
        (
            page_rect.x + page_rect.w * 0.5,
            page_rect.y + page_rect.h * 0.6,
        ),
    );
    paint(&mut app);
    assert!(app.toolkit.simple_file_tabs["pdf_editor"].tabs[0].dirty);
    press(&mut app, ToolkitHit::SimpleTabClose(0));
    paint(&mut app);
    assert!(app.overlays.alert.is_some(), "未保存修改关闭时应确认");
    press_alert_button(&mut app, 1);
    assert!(
        app.toolkit
            .simple_file_tabs
            .get("pdf_editor")
            .is_none_or(|tabs| tabs.tabs.is_empty())
    );
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn pdf_editor_exports_text_layer() {
    let dir = tempfile::tempdir().expect("临时目录");
    let source = dir.path().join("doc.pdf");
    std::fs::write(&source, super::pdf_preview::minimal_pdf()).expect("write pdf");
    let mut app = toolkit_app();
    open_generic(&mut app, "pdf_editor");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(8)), "导出文本动作");
    app.toolkit.simple.fields[0].set_text(source.to_str().expect("path"));
    app.toolkit.simple.fields[1].set_text("1");
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(8));
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("PDF 输出文档");
    let report = text(&app, output);
    assert!(report.contains("Saved:"), "{report}");
    assert!(dir.path().join("doc-text.txt").exists());
}

#[test]
fn image_tool_save_as_copies_generated_result() {
    let dir = tempfile::tempdir().expect("临时目录");
    let source = dir.path().join("in.png");
    std::fs::write(
        &source,
        winc_toolkit::utility_tools::qrcode_png("img", 40).expect("png"),
    )
    .expect("write");
    let mut app = toolkit_app();
    open_generic(&mut app, "image_converter");
    paint(&mut app);
    app.toolkit_file_opened(&source);
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::SimpleSave),
        "图像工具应有另存为按钮"
    );
    let custom = dir.path().join("download.png");
    app.toolkit_file_saved(&custom);
    let bytes = std::fs::read(&custom).expect("read saved");
    assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
    assert!(dir.path().join("in-converted.png").exists());
}

#[test]
fn regex_tester_reference_and_templates_panel_insert_and_apply() {
    let mut app = toolkit_app();
    open_generic(&mut app, "regex_tester");
    app.toolkit.simple.fields[0].set_text("ab");
    app.toolkit.simple.fields[0].set_caret(1, false);
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleAction(0)));
    assert!(has_hit(&app, ToolkitHit::SimpleAction(1)));

    // 打开快速参考，点击 token 在光标处插入。
    press(&mut app, ToolkitHit::SimpleAction(0));
    paint(&mut app);
    assert_eq!(
        app.toolkit.regex_panel,
        Some(crate::app::toolkit::RegexPanel::Reference)
    );
    assert!(has_hit(
        &app,
        ToolkitHit::RegexPanelTab(crate::app::toolkit::RegexPanel::Reference)
    ));
    assert!(has_hit(&app, ToolkitHit::RegexPanelPick(0, 0)));
    press(&mut app, ToolkitHit::RegexPanelPick(0, 0));
    paint(&mut app);
    assert_eq!(app.toolkit.simple.fields[0].text(), "a^b");

    // 分类折叠后条目隐藏，再展开恢复。
    press(&mut app, ToolkitHit::RegexPanelCategory(0));
    paint(&mut app);
    assert!(!has_hit(&app, ToolkitHit::RegexPanelPick(0, 0)));
    press(&mut app, ToolkitHit::RegexPanelCategory(0));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::RegexPanelPick(0, 0)));

    // 切到模板页签并应用邮箱模板：写入 pattern、flags 开关与样例文本并执行。
    press(
        &mut app,
        ToolkitHit::RegexPanelTab(crate::app::toolkit::RegexPanel::Templates),
    );
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::RegexPanelPick(0, 1)));
    press(&mut app, ToolkitHit::RegexPanelPick(0, 1));
    paint(&mut app);
    assert_eq!(
        app.toolkit.simple.fields[0].text(),
        r"[\w.+-]+@[\w-]+\.[\w.]+"
    );
    assert!(app.toolkit.simple.toggles[0], "模板 i 标志写入开关");
    let input = app.toolkit.generic.input.expect("输入文档");
    assert!(text(&app, input).contains("alice@example.com"));
    let output = app.toolkit.generic.output.expect("输出文档");
    let report = text(&app, output);
    assert!(report.contains("alice@example.com"), "{report}");

    // 点击面板外区域或关闭按钮收起面板。
    press(&mut app, ToolkitHit::RegexPanelClose);
    paint(&mut app);
    assert_eq!(app.toolkit.regex_panel, None);
    app.toolkit.simple.fields[0].set_text("x");
    app.toolkit.simple.action = None;
    press(&mut app, ToolkitHit::SimpleAction(0));
    paint(&mut app);
    assert!(app.toolkit.regex_panel.is_some());
    app.toolkit_click(ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(app.toolkit.regex_panel, None);
}

#[test]
fn image_tools_render_native_preview_cards() {
    let dir = tempfile::tempdir().expect("临时目录");
    let image_path = dir.path().join("in.png");
    std::fs::write(
        &image_path,
        winc_toolkit::utility_tools::qrcode_png("preview", 96).expect("png"),
    )
    .expect("write");
    let image_text = image_path.to_string_lossy().into_owned();

    // 二维码：生成后出现原生预览卡片，切到扫描模式后清除。
    let mut app = toolkit_app();
    open_generic(&mut app, "qrcode_tool");
    press(&mut app, ToolkitHit::SimpleOption(0, 0));
    app.run(winc_editor::Command::Insert("hello qr".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(
        matches!(
            app.toolkit.simple_preview,
            Some(crate::app::toolkit::SimplePreview::QrCode(ref pixels)) if pixels.width >= 64
        ),
        "二维码预览应根据生成结果构建"
    );
    assert!(has_hit(&app, ToolkitHit::SimplePreviewPane));
    press(&mut app, ToolkitHit::SimpleOption(0, 1));
    paint(&mut app);
    assert!(app.toolkit.simple_preview.is_none());
    // 扫描模式选中图片后显示源图预览，结果文本仍在输出窗格。
    app.toolkit.simple.fields[0].set_text(&image_text);
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(matches!(
        app.toolkit.simple_preview,
        Some(crate::app::toolkit::SimplePreview::SourceImage(_))
    ));

    // 色盲模拟：四宫格包含原图与三种色觉缺陷（用彩色 BMP 验证矩阵确实改变像素）。
    let color_path = dir.path().join("color.bmp");
    write_color_bmp(&color_path);
    let color_text = color_path.to_string_lossy().into_owned();
    let mut app = toolkit_app();
    open_generic(&mut app, "color_blindness_simulator");
    app.toolkit.simple.fields[0].set_text(&color_text);
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    match app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::ColorBlindness {
            ref original,
            ref protanopia,
            ref deuteranopia,
            ref tritanopia,
            ..
        }) => {
            assert_eq!(original.width, protanopia.width);
            assert_eq!(original.width, deuteranopia.width);
            assert_eq!(original.width, tritanopia.width);
            assert_ne!(original.rgba, protanopia.rgba);
            assert_ne!(original.rgba, deuteranopia.rgba);
            assert_ne!(original.rgba, tritanopia.rgba);
        }
        _ => panic!("应生成色盲四宫格预览"),
    }

    // PNG 压缩：输出成功后出现压缩前后对比卡片。
    let mut app = toolkit_app();
    open_generic(&mut app, "png_compressor");
    app.toolkit.simple.fields[0].set_text(&image_text);
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    match app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::PngCompare {
            ref before,
            before_bytes,
            ref after,
            after_bytes,
            ..
        }) => {
            assert!(before_bytes > 0 && after_bytes > 0);
            assert_eq!(before.width, after.width);
            assert_eq!(before.height, after.height);
        }
        _ => panic!("应生成 PNG 压缩前后预览"),
    }
    assert!(dir.path().join("in.min.png").exists());

    // 颜色转换：原生色样 + 11 阶明暗梯度 + 取值行，点击行复制。
    let mut app = toolkit_app();
    open_generic(&mut app, "color_converter");
    app.run(winc_editor::Command::Insert("#ff0000".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    match app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::Color {
            ref hex,
            ref shades,
            ref rows,
        }) => {
            assert_eq!(hex, "#ff0000");
            assert_eq!(shades.len(), 11);
            assert_eq!(shades[5], "#ff0000");
            assert!(
                rows.iter()
                    .any(|(label, value)| label == "RGB" && value == "rgb(255, 0, 0)")
            );
        }
        _ => panic!("应生成颜色预览"),
    }
    let hex_row = app
        .toolkit
        .simple_preview
        .as_ref()
        .and_then(|preview| match preview {
            crate::app::toolkit::SimplePreview::Color { rows, .. } => {
                rows.iter().position(|(label, _)| label == "HEX")
            }
            _ => None,
        })
        .expect("HEX 行");
    press(&mut app, ToolkitHit::SimplePreviewCopy(hex_row));
    paint(&mut app);
    assert_eq!(app.clipboard_text().as_deref(), Some("#ff0000"));

    // 图像元数据：输入窗格显示源图预览；图像转换：源图与结果对比并显示信息。
    let mut app = toolkit_app();
    open_generic(&mut app, "image_metadata");
    app.toolkit.simple.fields[0].set_text(&image_text);
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(matches!(
        app.toolkit.simple_preview,
        Some(crate::app::toolkit::SimplePreview::SourceImage(_))
    ));

    let mut app = toolkit_app();
    open_generic(&mut app, "image_converter");
    app.toolkit.simple.fields[0].set_text(&image_text);
    app.toolkit.simple.fields[1].set_text("32");
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::ImageCompare {
            before,
            after,
            info,
        }) => {
            assert_eq!(after.width, 32);
            assert!(before.width > 0);
            assert!(info.contains("PNG") && info.contains("32×"), "{info}");
        }
        _ => panic!("应生成图像转换对比预览"),
    }
}

/// 写一张 2×2 24 位 BMP：红、绿、蓝、白四色，用于验证色盲矩阵。
fn write_color_bmp(path: &std::path::Path) {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&(54_u32 + 16).to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(&54_u32.to_le_bytes());
    bytes.extend_from_slice(&40_u32.to_le_bytes());
    bytes.extend_from_slice(&2_i32.to_le_bytes());
    bytes.extend_from_slice(&2_i32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&24_u16.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&[0_u8; 16]);
    // 每行 2 像素 × 3 字节 = 6 字节，补齐到 4 字节对齐（8 字节）。
    let rows: [[[u8; 3]; 2]; 2] = [[[255, 0, 0], [0, 255, 0]], [[0, 0, 255], [255, 255, 255]]];
    for row in rows {
        for pixel in row {
            bytes.extend_from_slice(&pixel);
        }
        bytes.extend_from_slice(&[0, 0]);
    }
    std::fs::write(path, bytes).expect("write bmp");
}

#[test]
fn image_tools_paste_clipboard_image_and_files() {
    let dir = tempfile::tempdir().expect("临时目录");
    let mut app = toolkit_app();
    app.toolkit.prefs_path = Some(dir.path().join("tool_prefs.json"));
    let png = winc_toolkit::utility_tools::qrcode_png("paste", 64).expect("png");

    // 原始剪贴板图片：保存到应用数据目录并填入路径，自动解析图像元数据。
    open_generic(&mut app, "image_metadata");
    app.clipboard.copied_image = Some(png.clone());
    app.paste();
    paint(&mut app);
    let pasted = app.toolkit.simple.fields[0].text().to_owned();
    assert!(
        pasted.contains("pasted-images"),
        "剪贴板图片应落盘: {pasted}"
    );
    assert!(std::path::Path::new(&pasted).is_file());
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("PNG"));

    // 剪贴板中的图片文件：多文件进入批量队列（; 分隔）。
    let a = dir.path().join("a.png");
    let b = dir.path().join("b.png");
    std::fs::write(&a, &png).expect("write");
    std::fs::write(&b, &png).expect("write");
    open_generic(&mut app, "png_compressor");
    app.clipboard.copied_image = None;
    app.clipboard.copied_files = vec![a.clone(), b.clone()];
    app.paste();
    paint(&mut app);
    let joined = app.toolkit.simple.fields[0].text().to_owned();
    assert_eq!(
        joined,
        format!("{};{}", a.to_string_lossy(), b.to_string_lossy())
    );
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("Batch: 2 done, 0 failed"));
    assert!(dir.path().join("a.min.png").exists());
    assert!(dir.path().join("b.min.png").exists());

    // 剪贴板同时有文本和图片时按文本粘贴（不抢占工具的图片输入）。
    app.clipboard.copied_files.clear();
    open_generic(&mut app, "image_converter");
    app.clipboard.copied = Some("plain text".to_owned());
    app.clipboard.copied_image = Some(png);
    app.paste();
    paint(&mut app);
    assert!(app.toolkit.simple.fields[0].text().is_empty());
    let input = app.toolkit.generic.input.expect("输入文档");
    assert!(text(&app, input).contains("plain text"));
}

#[test]
fn video_gif_and_color_blindness_preview_and_export_variants() {
    let dir = tempfile::tempdir().expect("临时目录");
    // 生成一个两帧 GIF 作为输入，验证视频转 GIF 的结果预览。
    let seed = dir.path().join("in.gif");
    let frames = vec![
        winc_toolkit::extra_tools::GifFrame {
            width: 4,
            height: 4,
            rgba: [255, 0, 0, 255].repeat(16),
        },
        winc_toolkit::extra_tools::GifFrame {
            width: 4,
            height: 4,
            rgba: [0, 255, 0, 255].repeat(16),
        },
    ];
    winc_toolkit::extra_tools::encode_gif_frames(
        seed.to_str().expect("path"),
        None,
        Some(10),
        &frames,
    )
    .expect("encode gif");
    let gif = dir.path().join("in-output.gif");
    let mut app = toolkit_app();
    open_generic(&mut app, "video_to_gif");
    app.toolkit.simple.fields[0].set_text(&gif.to_string_lossy());
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::SingleImage { pixels, info }) => {
            assert_eq!((pixels.width, pixels.height), (4, 4));
            assert!(info.contains("Frames:"), "{info}");
            assert!(info.contains("FPS:"), "{info}");
        }
        _ => panic!("视频转 GIF 应生成结果预览"),
    }

    // 色盲模拟：全色盲模式显示第五格；可一次导出全部四种变体。
    let png = dir.path().join("source.png");
    std::fs::write(
        &png,
        winc_toolkit::utility_tools::qrcode_png("color", 32).expect("png"),
    )
    .expect("save png");
    let mut app = toolkit_app();
    open_generic(&mut app, "color_blindness_simulator");
    app.toolkit.simple.fields[0].set_text(&png.to_string_lossy());
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::ColorBlindness { achromatopsia, .. }) => {
            assert!(achromatopsia.is_none());
        }
        _ => panic!("色盲工具应生成四宫格预览"),
    }
    press(&mut app, ToolkitHit::SimpleOption(0, 3));
    paint(&mut app);
    match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::ColorBlindness { achromatopsia, .. }) => {
            assert!(achromatopsia.is_some());
        }
        _ => panic!("全色盲模式应保留预览"),
    }
    assert!(has_hit(&app, ToolkitHit::SimpleAction(1)));
    press(&mut app, ToolkitHit::SimpleAction(1));
    paint(&mut app);
    for name in [
        "source-protanopia.png",
        "source-deuteranopia.png",
        "source-tritanopia.png",
        "source-achromatopsia.png",
    ] {
        assert!(dir.path().join(name).exists(), "应导出 {name}");
    }
}

#[test]
fn table_tools_render_native_table_preview_and_sort() {
    let mut app = toolkit_app();
    open_generic(&mut app, "json_array_table");
    app.run(winc_editor::Command::Insert(
        r#"[{"name":"Bob","age":30},{"name":"Alice","age":25},{"name":"Carl","age":40}]"#.into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::Table(table)) => {
            assert_eq!(table.headers, vec!["name".to_owned(), "age".to_owned()]);
            assert_eq!(table.rows.len(), 3);
            assert_eq!(table.rows[0][0], "Bob");
            assert!(table.summary.contains("3 行"), "{}", table.summary);
            assert!(table.sortable);
        }
        _ => panic!("应生成表格预览"),
    }
    // 点击 name 表头：升序 → 降序 → 取消。
    assert!(has_hit(&app, ToolkitHit::SimpleTableSort(0)));
    press(&mut app, ToolkitHit::SimpleTableSort(0));
    paint(&mut app);
    let first = |app: &App| match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::Table(table)) => table.rows[0][0].clone(),
        _ => panic!("应保留表格预览"),
    };
    assert_eq!(first(&app), "Alice");
    press(&mut app, ToolkitHit::SimpleTableSort(0));
    paint(&mut app);
    assert_eq!(first(&app), "Carl");
    press(&mut app, ToolkitHit::SimpleTableSort(0));
    paint(&mut app);
    assert_eq!(first(&app), "Bob");
    assert_eq!(app.toolkit.simple_table_sort, None);

    // 重复检测：原生表格带顶部汇总，不可排序。
    let mut app = toolkit_app();
    open_generic(&mut app, "duplicate_detector");
    app.run(winc_editor::Command::Insert("a\nb\na\nc\nb".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::Table(table)) => {
            assert_eq!(table.headers, vec!["值".to_owned(), "数量".to_owned()]);
            assert!(table.summary.contains("总计 5"), "{}", table.summary);
            assert!(table.summary.contains("不重复 1"), "{}", table.summary);
            assert!(table.summary.contains("重复 4"), "{}", table.summary);
            assert!(!table.sortable);
            assert_eq!(table.rows[0], vec!["a".to_owned(), "2".to_owned()]);
        }
        _ => panic!("应生成重复检测表格预览"),
    }
    assert!(!has_hit(&app, ToolkitHit::SimpleTableSort(0)));
}

#[test]
fn batch_image_results_save_all_outputs() {
    let dir = tempfile::tempdir().expect("临时目录");
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).expect("out");
    let first = dir.path().join("a.png");
    let second = dir.path().join("b.png");
    let png = winc_toolkit::utility_tools::qrcode_png("save", 32).expect("png");
    std::fs::write(&first, &png).expect("write");
    std::fs::write(&second, &png).expect("write");
    let mut app = toolkit_app();
    open_generic(&mut app, "image_converter");
    app.toolkit.simple.fields[0].set_text(&format!(
        "{};{}",
        first.to_string_lossy(),
        second.to_string_lossy()
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    app.toolkit_file_saved(&out.join("chosen.png"));
    paint(&mut app);
    assert!(out.join("a-converted.png").exists());
    assert!(out.join("b-converted.png").exists());
    assert!(
        app.toolkit
            .message
            .as_ref()
            .is_some_and(|message| !message.error && message.text.contains('2')),
        "{:?}",
        app.toolkit.message
    );
}

#[test]
fn regex_tester_flags_and_inline_match_highlights() {
    let mut app = toolkit_app();
    open_generic(&mut app, "regex_tester");
    app.run(winc_editor::Command::Insert("a1 b22 AB".into()));
    app.toolkit.simple.fields[0].set_text(r"\d+");
    app.toolkit.simple.fields[1].set_text("#");
    paint(&mut app);
    let marks: Vec<(usize, usize)> = app
        .toolkit
        .regex_highlight_marks
        .iter()
        .map(|mark| (mark.from(), mark.to()))
        .collect();
    assert_eq!(marks, vec![(1, 2), (4, 6)], "应高亮两处数字匹配");

    // 忽略大小写切换后缓存失效，只命中末尾的 AB。
    app.toolkit.simple.fields[0].set_text("ab");
    paint(&mut app);
    assert!(app.toolkit.regex_highlight_marks.is_empty());
    press(&mut app, ToolkitHit::SimpleToggle(0));
    paint(&mut app);
    let marks: Vec<(usize, usize)> = app
        .toolkit
        .regex_highlight_marks
        .iter()
        .map(|mark| (mark.from(), mark.to()))
        .collect();
    assert_eq!(marks, vec![(7, 9)]);

    // u / y 开关存在并进入 flags；运行不报错。
    assert!(has_hit(&app, ToolkitHit::SimpleToggle(6)));
    assert!(has_hit(&app, ToolkitHit::SimpleToggle(7)));
    press(&mut app, ToolkitHit::SimpleToggle(6));
    press(&mut app, ToolkitHit::SimpleToggle(7));
    paint(&mut app);
    assert!(
        app.toolkit
            .regex_highlight_key
            .as_ref()
            .is_some_and(|key| key.3.contains('u') && key.3.contains('y'))
    );
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("Matches: 1"));
}

#[test]
fn color_converter_picker_writes_hex_and_auto_converts() {
    let mut app = toolkit_app();
    open_generic(&mut app, "color_converter");
    let input = app.toolkit.generic.input.expect("颜色输入文档");
    app.run(winc_editor::Command::Insert("#ff5733".into()));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleColorPicker));
    press(&mut app, ToolkitHit::SimpleColorPicker);
    paint(&mut app);
    let picker = app.overlays.color_picker.as_ref().expect("应打开取色器");
    let parts = picker.parts(app.layout.window.w, app.layout.window.h);
    let point = (
        parts.sv_box.x + parts.sv_box.w * 0.2,
        parts.sv_box.y + parts.sv_box.h * 0.2,
    );
    assert!(app.press_color_picker(point.0, point.1));
    app.release_color_picker();
    paint(&mut app);
    assert!(app.overlays.color_picker.is_some(), "取色器应保持打开");
    let hex = text(&app, input);
    assert!(
        hex.starts_with('#') && (hex.len() == 7 || hex.len() == 9),
        "取色后输入应为 HEX：{hex:?}"
    );
    let now = std::time::Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + std::time::Duration::from_millis(450));
    paint(&mut app);
    assert!(
        matches!(
            app.toolkit.simple_preview,
            Some(crate::app::toolkit::SimplePreview::Color { .. })
        ),
        "取色后应自动转换并显示颜色预览"
    );
    app.close_color_picker(false);
    paint(&mut app);
    assert!(app.overlays.color_picker.is_none());
}

#[test]
fn xml_xsd_tester_three_panes_auto_validate() {
    let mut app = toolkit_app();
    open_generic(&mut app, "xml_xsd_tester");
    paint(&mut app);
    assert_eq!(app.panes.rects.len(), 3, "XSD 测试器应有三栏工作区");
    let xml = app.toolkit.generic.input.expect("XML 文档");
    let xsd = app.toolkit.generic.aux.expect("XSD 文档");
    let output = app.toolkit.generic.output.expect("结果文档");
    app.run(winc_editor::Command::Insert("<qty>5</qty>".into()));
    paint(&mut app);
    focus_tool_doc(&mut app, xsd);
    paint(&mut app);
    app.run(winc_editor::Command::Insert(
        r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="qty" type="xs:positiveInteger"/></xs:schema>"#.into(),
    ));
    paint(&mut app);
    let now = std::time::Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + std::time::Duration::from_millis(450));
    paint(&mut app);
    assert!(
        text(&app, output).contains("XML is valid"),
        "自动校验应通过：{}",
        text(&app, output)
    );

    focus_tool_doc(&mut app, xml);
    paint(&mut app);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("<qty>0</qty>".into()));
    paint(&mut app);
    let now = std::time::Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + std::time::Duration::from_millis(450));
    paint(&mut app);
    assert!(
        text(&app, output).contains("is invalid"),
        "非法 XML 应报错：{}",
        text(&app, output)
    );
    assert!(text(&app, xsd).contains("xs:schema"));
}

#[test]
fn pdf_editor_multi_tab_workspace_switches_reuses_and_closes() {
    let dir = tempfile::tempdir().expect("临时目录");
    let first = dir.path().join("first.pdf");
    let second = dir.path().join("second.pdf");
    let pdf = super::pdf_preview::minimal_pdf();
    std::fs::write(&first, &pdf).expect("写 first.pdf");
    std::fs::write(&second, &pdf).expect("写 second.pdf");

    let mut app = toolkit_app();
    open_generic(&mut app, "pdf_editor");
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimplePick));
    app.toolkit_file_opened(&first);
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleTab(0)));
    assert!(has_hit(&app, ToolkitHit::SimpleTabClose(0)));
    assert_eq!(app.toolkit.simple.fields[0].text(), first.to_string_lossy());
    let output = app.toolkit.generic.output.expect("PDF 输出");
    assert!(text(&app, output).contains("Pages: 1"));

    // 打开第二个文档：新建标签并激活，保留各自字段。
    app.toolkit_file_opened(&second);
    paint(&mut app);
    let tabs = app
        .toolkit
        .simple_file_tabs
        .get("pdf_editor")
        .expect("标签状态");
    assert_eq!(tabs.tabs.len(), 2);
    assert_eq!(tabs.active, 1);
    assert_eq!(
        app.toolkit.simple.fields[0].text(),
        second.to_string_lossy()
    );
    app.toolkit.simple.fields[2].set_text("2");
    paint(&mut app);

    // 切回第一个标签：字段恢复为该标签自己的值。
    press(&mut app, ToolkitHit::SimpleTab(0));
    paint(&mut app);
    assert_eq!(app.toolkit.simple.fields[0].text(), first.to_string_lossy());
    assert_eq!(app.toolkit.simple.fields[2].text(), "1");
    press(&mut app, ToolkitHit::SimpleTab(1));
    paint(&mut app);
    assert_eq!(
        app.toolkit.simple.fields[0].text(),
        second.to_string_lossy()
    );
    assert_eq!(app.toolkit.simple.fields[2].text(), "2");

    // 再次打开同一路径复用标签并刷新激活，不重复新增。
    app.toolkit_file_opened(&first);
    paint(&mut app);
    let tabs = app
        .toolkit
        .simple_file_tabs
        .get("pdf_editor")
        .expect("标签状态");
    assert_eq!(tabs.tabs.len(), 2, "同路径应复用标签");
    assert_eq!(tabs.active, 0);

    // 关闭当前标签后自动激活相邻标签；全部关闭回到空状态。
    press(&mut app, ToolkitHit::SimpleTabClose(0));
    paint(&mut app);
    let tabs = app
        .toolkit
        .simple_file_tabs
        .get("pdf_editor")
        .expect("标签状态");
    assert_eq!(tabs.tabs.len(), 1);
    assert_eq!(
        app.toolkit.simple.fields[0].text(),
        second.to_string_lossy()
    );
    press(&mut app, ToolkitHit::SimpleTabClose(0));
    paint(&mut app);
    let tabs = app
        .toolkit
        .simple_file_tabs
        .get("pdf_editor")
        .expect("标签状态");
    assert!(tabs.tabs.is_empty());
    assert_eq!(app.toolkit.simple.fields[0].text(), "");
    assert_eq!(text(&app, app.toolkit.generic.output.expect("空输出")), "");
}

#[test]
fn structured_output_tools_render_copyable_rows_and_batch_table() {
    let mut app = toolkit_app();
    open_generic(&mut app, "number_base_converter");
    app.toolkit.simple.fields[0].set_text("16");
    app.run(winc_editor::Command::Insert("FF".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let rows = match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::Rows { rows }) => rows.clone(),
        _ => panic!("进制转换应生成字段卡片"),
    };
    assert!(
        rows.iter()
            .any(|(label, value)| label == "HEX" && value == "FF")
    );
    let hex_index = rows.iter().position(|(label, _)| label == "HEX").unwrap();
    assert!(has_hit(&app, ToolkitHit::SimplePreviewCopy(hex_index)));
    press(&mut app, ToolkitHit::SimplePreviewCopy(hex_index));
    assert_eq!(app.clipboard_text().as_deref(), Some("FF"));

    let mut app = toolkit_app();
    open_generic(&mut app, "timestamp_converter");
    app.run(winc_editor::Command::Insert("1700000000".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let rows = match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::Rows { rows }) => rows.clone(),
        _ => panic!("时间戳转换应生成字段卡片"),
    };
    let seconds = rows
        .iter()
        .position(|(label, value)| label == "Unix (seconds)" && value == "1700000000")
        .expect("应包含 Unix (seconds) 行");
    press(&mut app, ToolkitHit::SimplePreviewCopy(seconds));
    assert_eq!(app.clipboard_text().as_deref(), Some("1700000000"));

    // 批量图像转换输出生成状态/文件/详情表格。
    let dir = tempfile::tempdir().expect("临时目录");
    let first = dir.path().join("a.png");
    let second = dir.path().join("b.png");
    let png = winc_toolkit::utility_tools::qrcode_png("batch", 32).expect("png");
    std::fs::write(&first, &png).expect("write a");
    std::fs::write(&second, &png).expect("write b");
    let mut app = toolkit_app();
    open_generic(&mut app, "image_converter");
    app.toolkit.simple.fields[1].set_text("8");
    app.toolkit.simple.fields[0].set_text(&format!("{};{}", first.display(), second.display()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::Table(table)) => {
            assert_eq!(table.headers.len(), 3);
            assert_eq!(table.rows.len(), 2);
            assert!(table.rows.iter().all(|row| row[0] == "OK"));
            assert!(
                table.summary.starts_with("Batch: 2 done"),
                "{}",
                table.summary
            );
        }
        _ => panic!("批量图像工具应生成结果表格"),
    }
}

#[test]
fn json_array_table_matrix_toggle_copy_sort_and_export() {
    let mut app = toolkit_app();
    open_generic(&mut app, "json_array_table");
    paint(&mut app);
    assert!(
        !has_hit(&app, ToolkitHit::SimpleToggle(1)),
        "空输入默认不显示首行作表头"
    );

    // 对象数组不显示「首行作表头」。
    app.run(winc_editor::Command::Insert(
        r#"[{"name":"Bob","age":30},{"name":"Alice","age":25}]"#.into(),
    ));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    paint(&mut app);
    assert!(!has_hit(&app, ToolkitHit::SimpleToggle(1)));
    assert!(has_hit(&app, ToolkitHit::SimpleTableCopyTsv));
    assert!(has_hit(&app, ToolkitHit::SimpleTableCopyMarkdown));
    assert!(has_hit(&app, ToolkitHit::SimpleTableExportCsv));

    press(&mut app, ToolkitHit::SimpleTableCopyTsv);
    assert_eq!(
        app.clipboard_text().as_deref(),
        Some("name\tage\r\nBob\t30\r\nAlice\t25")
    );
    press(&mut app, ToolkitHit::SimpleTableCopyMarkdown);
    assert_eq!(
        app.clipboard_text().as_deref(),
        Some("| name | age |\n| --- | --- |\n| Bob | 30 |\n| Alice | 25 |")
    );

    // 排序后复制与导出都按当前排序输出。
    press(&mut app, ToolkitHit::SimpleTableSort(0));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleTableCopyTsv);
    assert_eq!(
        app.clipboard_text().as_deref(),
        Some("name\tage\r\nAlice\t25\r\nBob\t30")
    );
    let dir = tempfile::tempdir().expect("临时目录");
    let csv = dir.path().join("table.csv");
    press(&mut app, ToolkitHit::SimpleTableExportCsv);
    paint(&mut app);
    app.on_picked(
        crate::app::Pick::ToolkitSave {
            name: "table.csv".into(),
        },
        Some(csv.clone()),
    );
    assert_eq!(
        std::fs::read_to_string(&csv).expect("读取导出的 CSV"),
        "name,age\r\nAlice,25\r\nBob,30"
    );

    // 矩阵输入才显示「首行作表头」，默认列名按界面语言本地化。
    let mut app = toolkit_app();
    open_generic(&mut app, "json_array_table");
    app.run(winc_editor::Command::Insert(r#"[["a","b"],[1,2]]"#.into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SimpleToggle(1)));
    let first = winc_i18n::t!("tools-table-column", n = 1_u64).to_string();
    let second = winc_i18n::t!("tools-table-column", n = 2_u64).to_string();
    match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::Table(table)) => {
            assert_eq!(table.headers, vec![first, second]);
            assert_eq!(table.rows.len(), 2);
        }
        _ => panic!("应保留矩阵表格预览"),
    }
    press(&mut app, ToolkitHit::SimpleToggle(1));
    paint(&mut app);
    match &app.toolkit.simple_preview {
        Some(crate::app::toolkit::SimplePreview::Table(table)) => {
            assert_eq!(table.headers, vec!["a", "b"]);
            assert_eq!(table.rows, vec![vec!["1".to_owned(), "2".to_owned()]]);
        }
        _ => panic!("应保留矩阵表格预览"),
    }
}

#[test]
fn wide_table_preview_scrolls_horizontally() {
    use winit::event::MouseScrollDelta;

    let mut app = toolkit_app();
    open_generic(&mut app, "json_array_table");
    app.run(winc_editor::Command::Insert(
        r#"[{"a":1,"b":2,"c":3,"d":4,"e":5,"f":6,"g":7,"h":8}]"#.into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(
        app.toolkit.simple_table_max_scroll_x > 0.0,
        "宽表格应允许横向滚动"
    );
    let rect = app.toolkit.simple_table_rect.expect("表格矩形");
    let point = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    app.pointer.modifiers = winit::keyboard::ModifiersState::SHIFT;
    assert!(app.toolkit_scroll_wheel(point.0, point.1, MouseScrollDelta::LineDelta(0.0, -2.0)));
    assert!(
        app.toolkit.simple_table_scroll_x > 0.0,
        "滚动后应立即更新横向偏移：dx_state={} max_x={}",
        app.toolkit.simple_table_scroll_x,
        app.toolkit.simple_table_max_scroll_x
    );
    paint(&mut app);
    assert!(app.toolkit.simple_table_scroll_x > 0.0);
}

#[test]
fn markdown_toolbar_formats_and_outline_jumps() {
    let mut app = toolkit_app();
    open_generic(&mut app, "markdown_editor");
    paint(&mut app);
    for op in 0..=10 {
        assert!(
            has_hit(&app, ToolkitHit::MarkdownFormat(op)),
            "缺少 Markdown 格式按钮 {op}"
        );
    }
    assert!(has_hit(&app, ToolkitHit::MarkdownOutlineToggle));
    app.run(winc_editor::Command::Insert(
        "# First\n\n## Second\n\nbody".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::MarkdownOutlineToggle);
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::MarkdownOutlineItem(0)));
    assert!(has_hit(&app, ToolkitHit::MarkdownOutlineItem(1)));
    assert!(!has_hit(&app, ToolkitHit::MarkdownOutlineItem(2)));

    // 点击第二个标题：输入文档选区跳到对应行。
    press(&mut app, ToolkitHit::MarkdownOutlineItem(1));
    paint(&mut app);
    let input = app.toolkit.generic.input.expect("输入文档");
    let line = app
        .editor
        .documents
        .iter()
        .find(|doc| doc.id == input)
        .map(|doc| doc.selection.from())
        .expect("输入文档存在");
    assert_eq!(line, 9, "应跳到 ## Second 所在行");

    // 选中 body 后点击粗体格式按钮。
    let source = text(&app, input);
    let start = source.find("body").expect("body 文本");
    app.editor
        .documents
        .iter_mut()
        .find(|doc| doc.id == input)
        .expect("输入文档存在")
        .selection = Selection::new(start, start + 4);
    press(&mut app, ToolkitHit::MarkdownFormat(0));
    paint(&mut app);
    let text = text(&app, input);
    assert!(text.ends_with("**body**"), "{text}");
}

#[test]
fn markdown_tabs_scroll_auto_reveal_and_context_menu_activate() {
    let mut app = toolkit_app();
    open_generic(&mut app, "markdown_editor");
    for _ in 0..8 {
        paint(&mut app);
        press(&mut app, ToolkitHit::MarkdownTabNew);
    }
    paint(&mut app);
    assert_eq!(app.toolkit.markdown_docs.len(), 9);
    for (index, doc) in app.toolkit.markdown_docs.iter_mut().enumerate() {
        doc.title = format!("Very long markdown document title number {index}");
    }
    let last = app.toolkit.markdown_docs.len() - 1;
    let first_id = app.toolkit.markdown_docs[0].id.clone();
    let last_id = app.toolkit.markdown_docs[last].id.clone();
    app.toolkit.markdown_active = Some(first_id);
    app.toolkit.markdown_tab_seen_active = None;
    paint(&mut app);
    assert_eq!(app.toolkit.markdown_tab_scroll, 0.0);
    app.toolkit.markdown_active = Some(last_id);
    paint(&mut app);
    assert!(
        app.toolkit.markdown_tab_max_scroll > 0.0,
        "长标题列表应可横向滚动"
    );
    assert!(
        has_hit(&app, ToolkitHit::MarkdownTab(last)),
        "激活的最后一个标签应自动滚入可见区域"
    );
    let rect = app.toolkit.markdown_tab_rect.expect("标签栏矩形");
    let before = app.toolkit.markdown_tab_scroll;
    assert!(app.toolkit_scroll_wheel(
        rect.x + rect.w / 2.0,
        rect.y + rect.h / 2.0,
        winit::event::MouseScrollDelta::LineDelta(0.0, 2.0),
    ));
    assert!(
        app.toolkit.markdown_tab_scroll < before,
        "滚轮应能滚动标签栏"
    );

    // 滚回开头后右键菜单点「激活」。
    app.toolkit.markdown_tab_scroll = 0.0;
    paint(&mut app);
    let point = at(&app, ToolkitHit::MarkdownTab(0));
    assert!(app.toolkit_context_click(point.0, point.1));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::MarkdownTabMenuActivate(0)));
    press(&mut app, ToolkitHit::MarkdownTabMenuActivate(0));
    paint(&mut app);
    assert_eq!(app.markdown_active_index(), Some(0));

    // 中键点另一个标签：直接关闭该文档。
    let point = at(&app, ToolkitHit::MarkdownTab(1));
    app.on_mouse_move(point.0, point.1);
    app.on_mouse_down(MouseButton::Middle);
    app.on_mouse_up(MouseButton::Middle);
    paint(&mut app);
    assert_eq!(app.toolkit.markdown_docs.len(), 8, "中键应关闭标签");
}

#[test]
fn tool_config_visibility_follows_mode_and_format() {
    use crate::app::toolkit::simple::{MAX_CHOICES, MAX_TOGGLES, field_visible, toggle_visible};

    let mut choices = [0_usize; MAX_CHOICES];
    let mut toggles = [false; MAX_TOGGLES];
    toggles[0] = true;

    // 文件夹分析器：扫描仅保留路径与隐藏文件开关；搜索显示全部；文件检查仅路径。
    choices[0] = 0;
    assert!(!field_visible("folder_analyzer", 1, &choices, &toggles));
    assert!(!field_visible("folder_analyzer", 2, &choices, &toggles));
    assert!(!field_visible("folder_analyzer", 3, &choices, &toggles));
    assert!(toggle_visible(
        "folder_analyzer",
        0,
        &choices,
        &toggles,
        false
    ));
    assert!(!toggle_visible(
        "folder_analyzer",
        1,
        &choices,
        &toggles,
        false
    ));
    assert!(!toggle_visible(
        "folder_analyzer",
        2,
        &choices,
        &toggles,
        false
    ));
    choices[0] = 1;
    assert!(field_visible("folder_analyzer", 1, &choices, &toggles));
    assert!(field_visible("folder_analyzer", 2, &choices, &toggles));
    assert!(field_visible("folder_analyzer", 3, &choices, &toggles));
    assert!(toggle_visible(
        "folder_analyzer",
        0,
        &choices,
        &toggles,
        false
    ));
    assert!(toggle_visible(
        "folder_analyzer",
        1,
        &choices,
        &toggles,
        false
    ));
    assert!(toggle_visible(
        "folder_analyzer",
        2,
        &choices,
        &toggles,
        false
    ));
    choices[0] = 2;
    assert!(!field_visible("folder_analyzer", 1, &choices, &toggles));
    assert!(!toggle_visible(
        "folder_analyzer",
        0,
        &choices,
        &toggles,
        false
    ));
    assert!(!toggle_visible(
        "folder_analyzer",
        1,
        &choices,
        &toggles,
        false
    ));
    assert!(!toggle_visible(
        "folder_analyzer",
        2,
        &choices,
        &toggles,
        false
    ));

    // 图片转换：PNG / BMP 隐藏质量、背景与背景合成；JPEG 始终显示背景；WebP 随背景开关显示背景色。
    toggles[0] = true;
    for choice in [0, 3] {
        choices[0] = choice;
        assert!(!field_visible("image_converter", 3, &choices, &toggles));
        assert!(!field_visible("image_converter", 4, &choices, &toggles));
        assert!(!toggle_visible(
            "image_converter",
            0,
            &choices,
            &toggles,
            false
        ));
    }
    choices[0] = 1;
    assert!(field_visible("image_converter", 3, &choices, &toggles));
    assert!(field_visible("image_converter", 4, &choices, &toggles));
    assert!(toggle_visible(
        "image_converter",
        0,
        &choices,
        &toggles,
        false
    ));
    choices[0] = 2;
    assert!(field_visible("image_converter", 3, &choices, &toggles));
    assert!(field_visible("image_converter", 4, &choices, &toggles));
    toggles[0] = false;
    assert!(field_visible("image_converter", 3, &choices, &toggles));
    assert!(!field_visible("image_converter", 4, &choices, &toggles));
}

#[test]
fn send_to_base64_preserves_direction_and_mode() {
    use crate::app::toolkit::SendTarget;

    let mut app = toolkit_app();
    open_generic(&mut app, "html_codec");
    app.run(winc_editor::Command::Insert("<b>x</b>".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    app.toolkit.action = winc_toolkit::base64::Action::Decode;
    app.toolkit.mode_decode = winc_toolkit::base64::Mode::Url;
    press(&mut app, ToolkitHit::SendMenu);
    paint(&mut app);
    press(&mut app, ToolkitHit::SendPick(SendTarget::Base64Codec));
    paint(&mut app);
    assert_eq!(app.toolkit.active, Some(ToolId::Base64Codec));
    assert_eq!(
        app.toolkit.action,
        winc_toolkit::base64::Action::Decode,
        "发送到 Base64 不应改写用户当前方向"
    );
    assert_eq!(
        app.toolkit.mode_decode,
        winc_toolkit::base64::Mode::Url,
        "发送到 Base64 不应改写用户当前模式"
    );
}

#[test]
fn json_formatter_slot_preserves_other_preferences_when_saving_indent() {
    let dir = tempfile::tempdir().expect("临时目录");
    let prefs = dir.path().join("tool_prefs.json");
    std::fs::write(
        &prefs,
        r#"{"json_formatter":{"extra":"keep","values":{"indent":{"size":2,"use_tabs":false},"other":true}}}"#,
    )
    .expect("write prefs");
    let mut app = toolkit_app();
    app.toolkit.prefs_path = Some(prefs.clone());
    app.toolkit_load_prefs();
    app.toolkit.indent = winc_toolkit::json::Indent::Eight;
    app.toolkit.prefs_due = Some(std::time::Instant::now());
    app.toolkit_flush_prefs();
    let root: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&prefs).expect("read prefs"))
            .expect("prefs json");
    let slot = root
        .get("json_formatter")
        .and_then(|v| v.as_object())
        .expect("slot");
    assert_eq!(slot.get("extra").and_then(|v| v.as_str()), Some("keep"));
    let values = slot
        .get("values")
        .and_then(|v| v.as_object())
        .expect("values");
    assert_eq!(values.get("other").and_then(|v| v.as_bool()), Some(true));
    let indent = values
        .get("indent")
        .and_then(|v| v.as_object())
        .expect("indent");
    assert_eq!(indent.get("size").and_then(|v| v.as_u64()), Some(8));
}

#[test]
fn sql_formatter_uses_dialect_and_indent_dropdowns() {
    let mut app = toolkit_app();
    open_generic(&mut app, "sql_formatter");
    app.run(winc_editor::Command::Insert(
        "select id, name from users where age > 18".into(),
    ));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SqlSelect(0)));
    assert!(has_hit(&app, ToolkitHit::SqlSelect(1)));
    assert!(!has_hit(&app, ToolkitHit::SimpleField(0)));

    // 打开方言下拉，选择 PostgreSQL（索引 2）。
    press(&mut app, ToolkitHit::SqlSelect(0));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::SqlPick(0, 2)));
    assert!(has_hit(&app, ToolkitHit::SqlPick(0, 11)));
    assert!(has_hit(&app, ToolkitHit::SqlMenuDismiss));
    press(&mut app, ToolkitHit::SqlPick(0, 2));
    paint(&mut app);
    assert_eq!(app.toolkit.simple.fields[0].text(), "postgresql");
    assert!(app.toolkit.sql_menu.is_none());

    // 打开缩进下拉，选择 4 空格（索引 1）。
    press(&mut app, ToolkitHit::SqlSelect(1));
    paint(&mut app);
    press(&mut app, ToolkitHit::SqlPick(1, 1));
    paint(&mut app);
    assert_eq!(app.toolkit.simple.fields[1].text(), "4");
    let output = app.toolkit.generic.output.expect("SQL 输出");
    let sql = text(&app, output);
    assert!(sql.contains("\n    id"), "{sql}");

    // 再次打开菜单后点击遮罩关闭。
    press(&mut app, ToolkitHit::SqlSelect(0));
    paint(&mut app);
    app.toolkit_click(ToolkitHit::SqlMenuDismiss);
    paint(&mut app);
    assert!(app.toolkit.sql_menu.is_none());
}

#[test]
fn yaml_formatter_shows_document_stats() {
    use winc_i18n::t;

    let mut app = toolkit_app();
    open_generic(&mut app, "yaml_formatter");
    app.run(winc_editor::Command::Insert("a: 1\nb:\n  c: 2\n".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let meta = app.toolkit.simple_meta.clone().expect("YAML 统计信息");
    assert_eq!(
        meta,
        t!(
            "tools-yaml-stats",
            docs = 1_u64,
            keys = 3_u64,
            depth = 2_u64
        )
    );
}
